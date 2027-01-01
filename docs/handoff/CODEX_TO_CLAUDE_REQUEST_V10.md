# Claude Code 개발 요청 · dodoCAD v0.10.0

[동작·문구·배치 기준](../design/COMPREHENSIVE_IMPROVEMENT_SPEC_V10.md) · [브라우저 예제](../../design_preview/index.html) · [V9 회귀 기준](CODEX_TO_CLAUDE_REQUEST_V9.md)

다음 앱 구현 단계의 작업서다. 프리뷰의 연습용 객체·64변 근삿값은 앱에 넣지 않는다. 아래 경로는 저장소 루트 기준이다.

## 0. 절대 변경 금지

- `crates/dodo-render/src/gpu.rs`, `crates/dodo-render/src/shaders/scene_3d.wgsl`, `crates/dodo-render/src/window.rs`, `android/app/src/main/AndroidManifest.xml`을 수정하지 않는다.
- **compileSdk 37.1, minSdk 26 고정**. Gradle 설정·버전 번호를 변경하지 않는다. v0.10.0은 이 작업의 구분명이다.
- **JNI v1.5 총 29개 고정**. NativeBridge.kt 외부 선언과 jni_api.rs 등록의 순서·이름·시그니처·개수를 유지한다. 도구 ID, 문서 포맷, JSON version=1을 유지한다. 새 JNI 진입점은 없다. 작업 전후 보호 파일 해시와 기존 작업 트리 변경을 대조한다. 배포·릴리스는 범위 밖이다.

## 1. 전송 계약

`nativeExecuteAction(handle, actionJson)`에 다음 객체 중 하나를 문자열로 보낸다. 예제별 키 전체가 필수이며 여분 키는 거절한다. join/explode의 ID는 실행 시점 Editor의 선택에서 읽는다.

```jsonl
{"action":"explode"}
{"action":"join"}
{"action":"updateEntity","id":41,"kind":"arc","radiusMm":12.5,"startDeg":25,"sweepDeg":-90}
{"action":"updateEntity","id":42,"kind":"polyline","closed":true}
{"action":"updateLayer","layerId":2,"name":"가공선","colorHex":"#71CEFF","lineType":"hidden","extrudable":false}
{"action":"setGridVisible","visible":false}
{"action":"setView3D","preset":"front"}
```

id·layerId는 양의 u64(JSON 정수, Android는 기존 양의 Long 범위, Double 경유 금지), 치수·각도는 유한 f64, 스위치는 boolean이다. lineType은 continuous/center/hidden, preset은 iso/top/front/right만 받는다. setPolylineClosed 별칭은 두지 않는다. 격자 간격은 기존 setGridStep을 계속 사용한다.

```jsonl
{"version":1,"ok":true,"revision":51,"data":{"changed":true},"warnings":[],"error":null}
{"version":1,"ok":false,"revision":52,"data":null,"warnings":[],"error":{"code":"INVALID_DIMENSION","field":"sweepDeg","message":"회전각 범위를 확인하세요"}}
```

Fields::expect와 기존 형 검사 사용. 누락·초과·타입·열거값·모드 오류는 INVALID_EVENT, 수치·기하 오류는 INVALID_DIMENSION, 잘못된 대상은 NOT_FOUND, 잠금은 LAYER_LOCKED, 메시 실패는 INVALID_PROFILE이다. field는 관련 키 또는 null이다. 성공 시 실제 문서·선택·표시·카메라 변화만 changed=true다. 무변경에서 이력·확인 진동을 만들지 않는다. finish가 갱신하는 응답 revision과 docRevision은 구분한다.

다음은 기존 HUD data에 병합할 필드 예시다. selectionSummary가 없으면 null, 다중 선택이면 entity만 null이다. 기존 count/counts/bounds/layerId/construction 및 종류별 필드는 보존한다.

```json
{
  "showGrid": true,
  "selectionSummary": {
    "canJoin": false, "canExplode": false,
    "entity": {"id":41,"kind":"arc","radiusMm":12.5,"startDeg":295,"sweepDeg":90,"arcLengthMm":19.634954084936208}
  },
  "solidSummary":{"widthMm":10,"depthMm":20,"heightMm":5,"volumeMm3":1000,"triangleCount":12}
}
```

폴리선 entity에는 기존 vertexCount/closed/lengthMm/areaMm2에 `"canClose":true`를 추가한다. 두 정점의 호 유무를 Kotlin에서 추측하지 않도록 Rust가 판정한다. canJoin/canExplode/canClose는 bool이다. solidSummary는 해당 키의 유효한 메시가 없으면 null, 치수·체적은 f64, triangleCount는 usize다. 레이어 data 예시는 다음과 같다.

```json
{"activeId":2,"layers":[{"id":2,"name":"가공선","color":"#71CEFF","visible":true,"locked":false,"lineType":"hidden","extrudable":false,"entityCount":17}]}
```

응답 색상 키는 color다. entityCount는 usize다. 구 응답에서 showGrid=true, solidSummary=null, 결합·분해=false, 선종=continuous, extrudable=true, 개수 미상은 라벨 생략으로 처리한다. startDeg가 없으면 원호를 읽기 전용으로 두고 canClose 누락 시 3정점 미만 닫기를 막는다. 새 속성 없는 구 레이어는 미확인 기본값으로 덮어쓰지 않도록 편집을 막는다.

## 2. crates/dodo-core/src

### edit.rs · entity.rs · geom.rs · history.rs

1. Command에 `Explode { ids }`, `Join { ids }`, `UpdateLayer { layer, name, color, line_type, extrudable }`를 추가한다. ids는 Vec<EntityId>, 레이어 필드는 LayerId/String/[u8;3]/LineType/bool이다. 정렬·중복 제거 후 모든 ID의 존재·편집 가능 여부를 먼저 검사한다. 선택 요약과 실행은 같은 순수 계획 함수를 사용한다. 모달·초안·모드는 별도 UI 가드다.
2. Plan::build에서 모든 결과를 만든 다음 원본 제거와 결과 삽입을 하나의 changes로 커밋한다. Editor::execute의 전체 geometry.validate 전에는 문서·실제 next_id·선택을 바꾸지 않는다. 이 두 명령에서만 성공 후 touched의 새 ID로 select한다. 현재 prune_selection은 삭제된 선택을 복원하지 않는다. 이력 엔트리의 선택 전후 스냅샷을 해당 두 명령에 한해 보관하고 역재생·재실행 후 복원한다. 이력 200건 제한과 분기 폐기, 높이 병합을 유지한다.
3. Explode는 Rectangle 또는 Polyline(closed 또는 segments 길이 ≥2)에 Geometry::segments → Geometry::from_seg를 적용한다. 마지막 닫기 호를 포함한다. 개별 원본의 layer/construction을 복사한다. 열린 한 구간·원·주석은 건드리지 않는다.
4. Join은 Line, 회전각이 360° 미만인 Arc, 열린 Polyline의 양 끝만 노드 후보로 쓴다. 기존 extrude.rs의 1e-5 상수는 그대로 둔다. 별도 1e-4 mm 셀과 인접 8셀에서 실제 유클리드 거리 ≤ 허용차인 쌍을 union한다. 음수 좌표는 floor, 셀 이웃 계산은 오버플로를 방지한다. 대표점은 최소 (ID, 시작/끝 순번)으로 고정한다. 연쇄 근접으로 대표점까지 이동이 허용차를 넘으면 임의 왜곡을 피하도록 모호한 연결 오류를 반환한다.
5. 원본당 간선 하나인 무방향 다중 그래프에서 고립 단일 객체는 유지한다. 성분마다 홀수 차수 정점을 ID 순으로 짝지어 가상 간선을 넣고 Hierholzer 순회 후 가상 간선에서 자른다. 홀수점이 없으면 한 순환이다. 병렬 간선·자가 루프도 고유 간선 ID로 한 번씩 방문한다. 결과 수 max(1, 홀수점 수/2)를 검증한다. T 분기에서는 단일 간선 경로도 열린 2정점 폴리선으로 출력한다. 성분의 최소 EntityId에서 속성을 복사한다.
6. 역진은 segments 역순과 Seg::reversed를 함께 쓴다. 끝점을 대표점으로 맞추면서 내부 정점과 signed bulge=tan(sweep/4)를 보존한다. 호는 새 양 끝과 기존 bulge로 재구성한다. Geometry::from_path 또는 동등한 정점 조립을 사용한다. 닫힌 경로의 중복 끝점 제거, 퇴화·비유한 값·잘못된 2정점 폐합 거절, 전체 무효 시 원자 실패를 검증한다.
7. updateEntity는 단일 선택 id/kind 일치 후 Command::Replace로 보낸다. arc는 중심 유지, radiusMm>0, 유한 startDeg, 0<|sweepDeg|<360이다. 시작각은 먼저 360으로 나머지를 구한다. 음수면 시작각에 회전각을 더하고 절댓값을 저장한다. Geometry::Arc의 양수 불변식과 기존 validate 하한을 지킨다. 극소 입력은 검증 실패를 필드 오류로 반환한다. same/resized로 미편집 라디안과 반지름을 보존한다. polyline은 vertices 전체와 마지막 bulge를 유지하고 closed만 바꾼다. 닫기 조건은 정점 ≥3 또는 정점 ≥2이며 하나 이상 bulge != 0이다. 동일 결과는 replace 전에 중단한다.
8. document.rs의 Layer·LineType·parse_hex를 재사용한다. add_layer 이름 검증을 공유하되 자신의 ID는 중복 비교에서 제외한다. 기존 Layer를 복제해 네 필드만 바꾸고 다를 때만 Change::Layer 한 건을 추가한다. 삭제 후 재생성하지 않는다.

### camera.rs · extrude.rs · 렌더 경계

- Camera3D::fit(lo,hi,aspect) 후 yaw/pitch만 지정한다. iso=(0.55,0.82) rad, top=(0,85°), front=(0,5°), right=(FRAC_PI_2,5°)다. 도 단위는 to_radians로 변환한다. 기존 orbit의 5°..=85°와 projection을 유지한다. 일반 맞춤은 남아 있는 방향을 복사한다. 프리셋은 팬·줌을 초기화한다.
- **바닥 안전성**. |Z×back|≥cos(85°)이고 중심 광선의 |z|≥sin(5°)지만 FOV_Y=40°이므로 낮은 시점의 모든 픽셀을 이 식으로 보증할 수 없다. 필요 위치는 dodo-render/src/renderer.rs의 바닥 패스 호출 전이다. 실제 업로드할 지역 좌표 f32 역행렬과 뷰포트에서 near/far의 w 및 ray.z가 0이 될 수 있는 행을 검사한다. 수평선 NDC y=tan(pitch)/tan(FOV_Y/2) 근처의 픽셀 중심과 미분용 이웃까지 반올림 오차를 포함해 보수적으로 판정한다. 안전을 증명할 수 없으면 해당 프레임 바닥 패스만 생략한다. showGrid 선호와 메시 패스는 그대로 둔다. 정상 5°에서 격자를 일괄 숨기지 않는다. 보호 셰이더에 손대지 않는다.
- Mesh::bounds()의 hi−lo, Mesh::volume()의 양의 값, triangles().len()을 저장한다. extrude_loops 끝의 체적 검증 결과를 재사용해 체적 합산을 중복하지 않는다. 예컨대 내부 생성 함수가 검증한 체적과 메시를 같이 반환하고 기존 공개 함수는 메시만 반환한다. 경계도 fit과 요약이 공유한다. 새 메시를 복제하지 않는다.

## 3. crates/dodo-android-bridge/src

- session/actions.rs에서 위 액션을 분기한다. join/explode는 targets → edit_selection, 두 updateEntity는 기존 필드 검사 경로를 사용한다. 2D 전용 형상 변경은 3D에서 거절한다. updateLayer는 선택 없이 두 모드에서 실행한다. setGridVisible은 show_grid만 변경한다. setView3D는 Mode::Solid 및 유효 메시 확인 후 카메라를 교체한다. 실패 전 카메라를 지우지 않는다.
- session/summary.rs의 기존 (document_key, selection) 캐시에 가능 여부를 포함한다. 단일 Arc에 norm_angle(start).to_degrees()를 추가한다. 호버마다 그래프를 만들지 않는다.
- session.rs에 show_grid: bool=true를 두고 with_frame의 두 show_grid: true를 교체한다. model()의 가변 대여 전에 표시값을 복사한다. 불러오기·모드 전환 시 유지한다. hud()는 showGrid와 현재 computed_solid의 유효한 요약만 읽는다. Solid에 revision별 요약과 경계를 둔다. whole_solid 성공·실패 캐시와 selected_solid 키를 유지한다. 2D 5,000개·선택 256개 채움 제한, Model/STL 무제한 정책을 보존한다.
- engine.rs Worker::publish에서 키 비교 전에 문서 키 변화를 동기화한다. 기존 edit_layers와 open의 증가 처리를 한 곳으로 합친다. 마지막 (document_serial, history.position()) 또는 레이어 메타·활성 변경 표시가 달라지면 layers_revision을 한 번만 올린다. 포인터 경로에서는 상수 시간 비교만 한다. 일반 그리기·삭제·이동·Undo/Redo·문서 교체도 빠뜨리지 않는다. Session::layers()에서 entities() 한 번으로 LayerId→개수를 모아 목록과 합친다. O(E+L)이다. 같은 키면 JSON 문자열을 그대로 재사용한다.
- 게시 전 현재 3D 모델을 준비한다. 높이 편집 후 hud()가 렌더보다 먼저 호출돼도 이전 요약이 남지 않게 한다. 렌더에서 뒤늦게 새 Solid를 만들면 요약 revision 변화 시 한 번 재게시한다. hud(&self) 안에서 돌출하지 않는다. 카메라·스냅·격자 변경은 mesh_revision을 건드리지 않는다.

## 4. Android 구현 순서

기준 경로는 `android/app/src/main/java/com/dodocad/app/`이다.

| 파일 | 작업 |
|---|---|
| bridge/CadModels.kt, viewmodel/NativeState.kt | CadJson, HudState, SelectionSummary, EntityDetails, LayerInfo에 위 선택 필드와 SolidSummary 추가. null·구 버전 기본값 처리. NativeStateReader의 동일 문자열 재파싱 방지 유지 |
| viewmodel/CadActions.kt | 액션 빌더, 시작각·회전각 PropertyField, Arc.values 및 PropertyDraft 검증 추가. closed는 Boolean으로 직렬화. 회전각에 음수 키 허용 |
| viewmodel/CadViewModel.kt | commands에서 act/dialogRequest 직렬화. acting·busy·draftDirty 검사, guardDraft 및 적용 오류 유지. LayerDialog 상태를 None/Add/Edit(id)/Delete(id) 중 하나로 올리고 modalOpen에 OR. 대상·초안·문서 교체 시점 검증. 성공 때만 닫기 |
| ui/components/PropertiesSheet.kt, ui/input/CadKeyboardShortcuts.kt | 배열 위 두 버튼과 Arc 입력·Polyline 스위치. KEYCODE_J/X는 수정키 없는 첫 KeyDown만 처리. allowed에서 modalOpen·typing·PDF·3D·전송 중·초안·가능 플래그 검사. Ctrl/Meta+X 잘라내기 보존 |
| ui/components/LayerSheet.kt, MainActivity.kt | 로컬 adding·삭제 대상과 편집 창을 공유 상태로 대체. LayerActions 확장, 개수·선종·연필과 EditLayerDialog 구현. Activity.onKeyDown·Compose preview·BackHandler 모두 같은 modalOpen 참조. 내부 IME는 통과 |
| ui/components/TopCadBar.kt | SnapMenu의 !solid 열기 제한 제거. 표시 스위치와 간격을 맨 위에 두고 OSNAP만 !solid에서 생성 |
| viewmodel/AppSettings.kt, ui/components/SettingsDialog.kt | showGrid: Boolean = true와 AppSettingsStore 읽기·쓰기 추가. DrawingSection에 스위치, DraftSaver의 pdfColorMode.id 뒤 **14번째**로 append. restoreSettings는 flag(13,true). 기존 인덱스 불변 |
| viewmodel/CadViewModel.kt, MainActivity.kt | 상단 변경과 설정 적용을 한 경로로 직렬화. 저장 실패 시 이전 값으로 복구·알림. restore/load 및 새 세션에도 표시값 전달. 설정 취소는 무변경. CanvasControls에 카드·뷰 칩·상단 맞춤·하단 높이를 실측 배치. 자유 오빗 후 활성 칩 해제. 문자열은 리소스화 |

## 5. 완료 판정

- **Core** — 회전 사각형 4선, 음수 bulge 포함 폐합 분해, 한 구간 제외, 역순·셔플·셀 경계·음수 좌표·허용차 직전/동일/직후, 두 반원 고리, T 분기 2경로, 8자 고리 1경로, 다성분·고립·혼합 레이어 최소 ID와 보조선, 잠금·누락·퇴화 무변경, Undo/Redo ID·선택·공간 인덱스 일치.
- **속성·레이어** — 중심 고정과 −90° 정규화, 0/±360/비유한 거절, 직선 2정점 닫기 거절·2정점 호 허용·재폐합 bulge 보존. 이름 공백·중복·255/256자·잘못된 HEX·선종, 외부 색 보존, 동일값 무이력, 숨김·잠금·활성 보존. DWG/DXF 불러오기와 문서 저장·복구 왕복 확인.
- **Bridge** — 7개 예제 성공과 키 누락·여분·타입·모드·stale ID 오류 봉투. 구 HUD/레이어 파싱. 1,000회 이동·호버·줌·팬·선택 중 layers_revision 증가·건수 재계산·재게시 각각 0회. 생성·삭제·레이어 이동·분해·결합·Undo/Redo·같은 이력 위치 문서 교체 시 개수 검증. 전체 돌출 실패 캐시와 256/257, 5000/5001 경계 회귀.
- **3D** — camera3d_projects_target_to_center 및 극단 종횡비·각 프리셋 후 orbit(0,0), 팬·줌·맞춤·큰 좌표, 유한 행렬·바닥 광선·위험 행 차단 검증. 10×20×5 직육면체 체적 1,000 mm³, 구멍·다중 윤곽·높이 드래그·실패 null·복구 검증. 생성 revision당 요약 1회, HUD 1,000회와 오빗·프리셋 전환에서 재계산·GPU 재업로드 0회.
- **Android** — AppSettingsStore와 DraftSaver 13/14필드·손상·재설정·취소·재시작. 2D/3D 표시 동기화와 G 독립. 레이어 세 창 및 V9 모든 창에서 J/X/K/삭제/Undo/Back/키 반복·회전·IME·초점 복귀. 고정 도크 초안, 모따기·모깎기 첫 변 유지, 배열·PDF·자동 저장 보호 회귀. 320/360/412dp, 저높이 가로, 600/840dp 이상, 글자 200%, TalkBack·펜·키보드에서 48dp와 비중첩을 실측한다.

```sh
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
./scripts/build-android-rust.sh
cd android
./gradlew :app:testDebugUnitTest :app:lintDebug :app:assembleDebug
./gradlew :app:connectedDebugAndroidTest
```

Rust 등록 검사와 NativeBridgeTest로 29개 전부의 서명과 호출을 확인한다. 보호 파일 비교, 명령별 결과·건너뛴 사유, 측정 카운터, 기기별 캡처를 제출한다. 브라우저 예제, 앱 빌드, 실제 기기 계측 결과를 구분한다.
