# Claude Code 개발 요청 · dodoCAD v0.8.0

[UI 명세](../design/ADVANCED_CAD_SPEC_V8.md) · [HTML 시안](../../design_preview/index.html) · [V7 인계서](CODEX_TO_CLAUDE_REQUEST_V7.md)

현재 기준은 도구 24개와 JNI v1.4의 네이티브 메서드 28개다. 이번 요청은 도구 26개, JNI v1.5의 메서드 29개를 목표로 한다. 아래는 구현 계약이며 시안은 실제 기하 연산을 대신하지 않는다.

## 1. Rust Core

### crates/dodo-core/src/history.rs

- `const MAX_HISTORY: usize = 200;`을 두고 undo를 VecDeque로 관리한다. 비어 있지 않은 커밋만 redo를 비우고 뒤에 추가한다. 200개를 넘기면 앞에서 제거하고 그 트랜잭션의 serial을 `base_serial`에 저장한다. 초기값은 0이다. undo는 뒤에서 꺼내 역순 적용하고 redo는 정순 적용한다. 높이 병합은 기존 한 칸을 유지하면서 새 serial을 발급한다.
- `last_serial`은 커밋·병합 때만 단조 증가하며 만료·undo·redo·분기에서 재사용하지 않는다. `position()`은 `undo.back().map_or(base_serial, |t| t.serial)`이다. 새 상태의 위치는 단조 증가한다. undo로 과거 상태에 돌아가면 해당 위치를 복원해야 한다. 모든 동작에서 증가시키면 기존 dirty·docRevision·캐시의 동일 상태 판별이 깨진다. 예를 들어 201회 커밋 후 200회 undo하면 위치 1, redo하면 2, 여기서 새 커밋하면 202다.

### crates/dodo-core/src/edit.rs

기존 Editor::execute와 변경 목록 작성 경로에 아래 Command를 추가한다. id는 EntityId, ids는 Vec<EntityId>, layer는 LayerId, 점은 Vec2, 실수는 f64, 개수는 usize다. 거리 단위는 mm, 코어 각도는 라디안이다.

| 명령 | 동작 |
|---|---|
| `Command::Extend { id, pick }` | 열린 선·호·폴리선에서 pick과 가까운 끝을 택한다. 끝 선분은 바깥쪽 반직선, 호는 같은 중심·반지름의 진행 방향으로 연장한다. 자신을 제외한 보이는 경계의 유한 선분·호·원과 만나는 첫 양의 교점을 쓴다. 잠긴 경계는 참조만 한다. 기존 끝과 같은 교점, 닫힌 대상, 한 바퀴 이상, 교점 없음은 거절한다. 폴리선의 마지막 또는 첫 구간만 바꾸고 호 구간은 bulge를 다시 계산한다. |
| `Command::Chamfer { first, pick_first, second, pick_second, distance }` | 필렛과 같은 두 직선과 보존할 쪽을 지정한다. 무한 직선 교점에서 각 보존 방향으로 distance만큼 물려 두 끝을 바꾸고 첫 선의 레이어와 보조선 상태로 연결선을 만든다. 0이면 교점만 공유한다. 동일 객체·평행·음수·퇴화·길이 부족은 거절한다. |
| `Command::SetEntityLayer { ids, layer }` | 대상 레이어 존재·표시·잠금 검사 후 각 Entity.layer만 교체한다. 활성 레이어는 유지한다. |
| `Command::SetEntityConstruction { ids, construction: bool }` | Entity.construction을 일괄 갱신하고 돌출 단면 캐시를 무효화한다. |
| `Command::RectangularArray { ids, rows, cols, dx, dy }` | 행 r, 열 c를 0부터 순회하며 (0,0)을 건너뛰고 원본을 (c·dx, r·dy)만큼 평행 이동한다. |
| `Command::PolarArray { ids, center, count, angle, rotate_items: bool }` | i=1…count−1. 한 바퀴는 i·angle/count, 부분 호는 i·angle/(count−1)로 마지막 각도까지 포함한다. 켜면 center를 기준으로 세트 전체를 회전한다. 끄면 선택 경계 중심 P를 회전한 P′와의 차이 P′−P만큼 세트 전체를 이동한다. P=center이면 끈 상태에서 완전 중복되므로 중심 변경을 안내한다. |

모든 변경은 **명령당 Undo/Redo 한 건**이다. 중복 ID를 제거하고 존재·가시성·잠금·기하·유한값을 모두 검사한 뒤 한 번만 커밋한다. 실패 또는 동일값은 부분 수정, 이력, redo 소실이 없어야 한다. 복사 시 레이어·보조선·문자·치수 속성을 계승하고 새 ID를 부여한다. redo는 같은 ID로 복원한다. 배열은 원본 선택을 유지한다.

두 배열 모두 빈 선택을 거절한다. 행·열 ≥ 1, 총 세트 ≥ 2, 반복 축 간격 ≠ 0, 원형 각도는 0 < |angle| ≤ 2π다. 세트 수 N과 **추가 객체 수 ids.len() × (N − 1) ≤ 500**을 checked_mul 및 checked_sub로 할당 전에 검증한다. 초과·오버플로는 동일한 상한 오류다. UI 검증을 통과해도 코어에서 재검증한다.

## 2. crates/dodo-android-bridge/src

### session.rs와 액션

Tool::ALL에 `(Tool::Extend, "extend")`, `(Tool::Chamfer, "chamfer")`를 더해 26개로 만든다. 문자열 왕복, 안내, 터치·취소·미리보기 분기를 모두 연결한다. 모따기는 Fillet의 picks 흐름을 공유한다. `submit_dimension("length", …)`는 모따기일 때만 0도 허용하고 기본 거리는 5 mm다. 기존 양수 검증은 보존한다.

`Session::execute_action(&mut self, action_json: &str) -> ApiResult<bool>`은 action으로 분기한다. 편집 대상은 실행 시점의 editor.selection()이다. 선택 변경 중에는 이전 초안을 보내지 않는다. true는 선택 또는 문서의 실제 변화, false는 성공했으나 변화 없음이다. 선택만 바뀌면 HUD만 갱신하고 docRevision과 저장 상태는 유지한다.

| JSON 요청 예시 | 의미 |
|---|---|
| `{"action":"selectAll"}` | 진행 중인 편집 단계를 정리하고 보이고 잠기지 않은 모든 객체를 선택한다. |
| `{"action":"clearSelection"}` | 현재 선택을 비운다. |
| `{"action":"setEntityLayer","layerId":2}` | 선택 전체를 이동한다. |
| `{"action":"setEntityConstruction","construction":true}` | 선택 전체를 보조선으로 바꾼다. |
| `{"action":"updateEntity","id":7,"kind":"line","lengthMm":80,"angleDeg":30}` | 하나만 선택되어 있고 id·kind가 일치할 때 기존 Command::Replace를 사용한다. |
| `{"action":"rectangularArray","rows":2,"cols":3,"dx":20,"dy":20}` | dx와 dy는 mm다. |
| `{"action":"polarArray","cx":0,"cy":0,"count":6,"angleDeg":360,"rotateItems":true}` | cx와 cy는 mm다. rotateItems를 rotate_items로 매핑한다. |

updateEntity는 아래 표의 편집 필드 전부를 받는다. 직선은 a를 고정해 b를 재계산한다. 원·사각형의 중심과 문자 삽입점을 유지한다. 길이와 크기는 양수, 내용은 공백만으로 구성할 수 없다. 경계에서 도와 라디안을 한 번만 변환한다. 읽기 전용 종류는 거절한다.

잘못된 JSON·알 수 없는 action·잘못된 형식은 한국어 ApiError로 변환한다. 예를 들어 INVALID_EVENT “요청 형식을 확인하세요”, INVALID_DIMENSION과 field=rows “행 수는 1 이상의 정수로 입력하세요”, LAYER_LOCKED “잠긴 레이어는 변경할 수 없습니다”, NOT_FOUND “선택한 객체를 찾을 수 없습니다”를 사용한다. 누락·추가 키, 문자열 숫자, 소수 개수, 비유한값, 범위 밖 정수, 빈 편집 선택은 변경 전에 차단한다. 상한 문구는 “사본은 최대 500개까지 만들 수 있습니다. 개수를 줄이세요.”로 통일한다.

### Session::hud()의 selectionSummary

기존 selection ID 배열과 모든 V7 키를 유지한다. 미선택은 null, 구버전에서 키가 없어도 null로 읽는다. 아래 두 예시는 HUD 내부의 selectionSummary 값이다.

```json
{
  "count": 1, "counts": {"line": 1},
  "bounds": {"minX": 10, "minY": 20, "maxX": 90, "maxY": 20, "widthMm": 80, "heightMm": 0},
  "layerId": 2, "construction": false,
  "entity": {"id": 7, "kind": "line", "lengthMm": 80, "angleDeg": 0}
}
```

```json
{
  "count": 3, "counts": {"line": 2, "circle": 1},
  "bounds": {"minX": -10, "minY": 0, "maxX": 90, "maxY": 30, "widthMm": 100, "heightMm": 30},
  "layerId": null, "construction": null, "entity": null
}
```

count는 양의 정수이며 counts의 양수 값 합과 같다. bounds는 월드 mm 단위 축 정렬 합집합이다. 두 최솟값과 최댓값의 중점이 기본 배열 중심이다. layerId는 공통 정수 ID, construction은 공통 불리언이다. 각각 독립적으로 혼합일 때만 null이다. 단일 entity는 정수 id와 아래 kind 및 해당 행의 필드를 포함한다. 단위를 붙이지 않은 수치도 JSON number이며 표시용 문자열로 반올림하지 않는다.

| kind | 편집 필드 | 추가 읽기 전용 필드 |
|---|---|---|
| line | lengthMm, angleDeg | 없음 |
| circle | radiusMm | circumferenceMm, areaMm2 |
| rectangle | widthMm, heightMm, rotationDeg | areaMm2 |
| arc | 없음 | radiusMm, sweepDeg, arcLengthMm |
| polyline | 없음 | vertexCount(정수), closed(불리언), lengthMm, areaMm2(열리면 null). 호 구간 포함 |
| text | content(문자열), heightMm, rotationDeg | 없음 |
| dimension | 없음 | dimensionKind(linear/radius/angular/leader), displayValue(사용자 재정의 포함 문자열) |

선택이나 문서가 바뀔 때만 요약을 다시 계산한다. 포인터 이동마다 전체 문서를 순회하지 않는다.

### jni_api.rs · JNI v1.5

Rust 등록 테스트의 METHODS.len() 기대값도 29로 바꾼다. 기존 28개 등록과 서명을 유지하고 `native_execute_action(handle: jlong, action_json: JString) -> JString` 하나를 추가한다. 기존 native_method! 패턴과 Env·JObject 래퍼를 따르고 Kotlin `nativeExecuteAction` 서명은 `(JLjava/lang/String;)Ljava/lang/String;`이다. engine::request에서 session.execute_action을 호출해 data에 `{"changed":true}` 또는 false 값을 담은 객체를 반환한다. 실패 시 data=null, error={code,message,field}다. 기존 version=1, ok, revision, warnings, error 봉투와 JNI_OnLoad의 JNI_VERSION_1_6을 유지한다. v1.5는 앱의 계약 번호다.

## 3. Android와 복구

기준 디렉터리는 android/app/src/main/java/com/dodocad/app이다.

- NativeBridge.kt에 `external fun nativeExecuteAction(handle: Long, actionJson: String): String`을 선언한다. bridge/CadNativeBridge.kt의 executeAction은 기존 응답 파서를 사용한다. JSON은 인코더로 작성한다.
- bridge/CadModels.kt에 CadTool.Extend, CadTool.Chamfer, SelectionSummary와 단일 기하별 모델, `HudState.selectionSummary: SelectionSummary? = null`을 추가한다. 혼합 null과 false를 구분한다.
- viewmodel/CadViewModel.kt에 ToolTab.Edit 두 도구와 CadPanel.Properties, selectAll, clearSelection, setEntityLayer, setEntityConstruction, updateEntity, rectangularArray, polarArray를 연결한다. 기존 commands에서 직렬화하고 settle로 HUD·레이어·화면을 갱신한다. 요청 중 중복 탭을 막고 실패 시 시트와 초안을 유지한다.
- MainActivity.kt의 InspectorTabs, 패널 제목, 본문 분기를 세 종류로 처리한다. ui/components/PropertiesSheet.kt와 ArrayDialog.kt를 신설하고 CadIcons.kt·CadLabels.kt·res/values/strings.xml에 경로, 레이블, 오류와 접근성 문구를 추가한다. PrecisionHud 진입과 3열 접기·복원을 보존한다.
- ui/input/CadKeyboardShortcuts.kt의 command 분기에 Ctrl+A/Meta+A, plain에 E와 K를 추가한다. A 단독·키패드 우선순위·문자 입력 보호를 유지한다. 모달·PDF·3D·키 반복 및 포커스 이동을 확인한다.

### restore() 손상 복구

1. 자동 저장이 꺼졌거나 파일이 없으면 기존 샘플 흐름을 유지한다. AtomicFile.readFully()로 백업 복구를 먼저 시도한다. 권한·일시적 I/O·지원하지 않는 버전을 손상으로 단정하지 않는다.
2. 읽은 바이트가 파싱·문서 구조 검증에서 손상으로 확정된 경우에만 동일한 commands 큐에서 filesDir의 `autosave.dodo.json.corrupt-<시각>-<고유값>`으로 원본을 덮어쓰기 없이 격리한다. 이동 실패 시 원본을 보존하고 해당 세션의 자동 덮어쓰기를 막는다. 분류가 불가능한 실패도 원본을 보호한다.
3. 현재 설정의 기본값을 적용한 샘플을 불러오고 applySnaps·settle 후 샘플 제목과 깨끗한 savedRevision을 설정한다. 격리 성공 시 “자동 저장 파일이 손상되어 별도로 보관하고 샘플 도면을 열었습니다”를 한 번 알린다. 실패 시 “복구 파일을 보존하기 위해 자동 저장을 중지했습니다”를 표시한다. 정상 복원은 기존 제목·미저장 상태를 유지한다.

## 4. 검증 및 완료 조건

- crates/dodo-core/tests/editing.rs에서 양 끝 연장·호·열린 폴리선·가장 가까운 경계·교점 없음, 5/0 mm 모따기·같은 선·평행·과거리, 혼합 속성 일괄 변경과 잠긴 한 건의 전체 실패를 검증한다. 각 성공은 undo 한 번으로 원본 복원, redo 한 번으로 같은 ID와 좌표 복원을 확인한다.
- 직사각형 1×1 거절, 1×501 단일 500개 성공, 1×502 실패, 두 객체 251세트 성공·252세트 실패, 정수 곱 오버플로를 검사한다. 원형도 같은 상한과 ±360° 중복 방지, 180° 끝 포함, 회전 켜기·끄기와 중심 일치를 확인한다. 이력 201건, 만료 후 분기·병합·실패한 편집의 redo 보존을 검사한다.
- 브리지에서 도구 26개 왕복, 액션 7종, 네 기하 갱신, 잘못된 요청의 한국어 오류, selectionSummary 7종·혼합·null과 docRevision 불변을 검증한다.
- NativeBridgeTest 계측에서 네이티브 메서드 수를 **29개**로 수정하고 실제 등록·호출과 오류 응답을 검사한다. CadJsonTest는 구버전·혼합·치수, KeyboardShortcutsTest는 Ctrl/Meta+A·A·E·K와 입력 보호, PropertiesActionTest는 요청 키·다중행 이스케이프·상한·초안 유효성을 검사한다. 정상·손상·격리 실패·자동 저장 해제·재실행도 계측한다.
- 저장소 루트에서 `cargo test -p dodo-core --test editing`, `cargo test -p dodo-android-bridge`를 실행한다. Android용 네이티브 라이브러리를 갱신한 뒤 android에서 `./gradlew :app:testDebugUnitTest :app:connectedDebugAndroidTest`를 실행한다. 320/360/412dp, 320dp 인스펙터, 큰 글꼴, TalkBack, 물리 키보드, IME와 낮은 가로 화면을 확인한다. 런타임 결과와 미검증 항목을 구분해 보고한다.
- README.md에 v0.8.0, JNI v1.5(29개 메서드), 도구·단축키·사본과 이력 상한·복구 정책을 반영한다. gpu.rs, scene_3d.wgsl, window.rs, AndroidManifest.xml, build.gradle.kts(compileSdk 37.1, minSdk 26)는 변경하지 않는다. 태블릿 3열, v0.5.2/v0.6.0/v0.7.0의 모든 기능과 최적화를 보존한다. DWG·DXF, 설정, 영역 PDF, 스냅·정밀 HUD, 2D↔3D, 저장 복원과 대형 도면 성능을 회귀 확인한다.
