# Claude Code 개발 요청서 · dodoCAD v0.9.0 안정화

[UX 명세와 확정 문구](../design/STABILITY_OPTIMIZATION_SPEC_V9.md) · [HTML 시안](../../design_preview/index.html) · [V8 계약](CODEX_TO_CLAUDE_REQUEST_V8.md)

이 문서는 다음 구현 단계의 요청이다. HTML 검증 결과와 앱 구현·테스트 결과를 구분한다. 아래 경로에서 Android 소스의 기준은 `android/app/src/main/java/com/dodocad/app/`이다.

## 변경 경계

- **JNI v1.5의 29개 메서드를 그대로 유지한다.** NativeBridge.kt 선언과 jni_api.rs 등록의 이름·시그니처·순서·개수, 기존 응답 봉투와 도구 ID를 바꾸지 않는다. 새 미리보기는 Rust 내부 API와 기존 Overlay·HUD를 쓴다.
- **변경 금지** — `gpu.rs`, `scene_3d.wgsl`, `window.rs`, `AndroidManifest.xml`, 모든 `build.gradle.kts`. compileSdk 37.1, minSdk 26, versionCode·versionName 등 버전 번호를 유지한다. v0.9.0은 이번 작업과 README의 구분명이다.
- 기존 편집·레이어 잠금·선택·스냅·DWG/DXF·영역 PDF·키패드·태블릿 도크와 모바일 시트 동작을 보존한다. 기존 변경분을 분리해 확인하고 무관한 정리나 배포는 하지 않는다.

## 1. Rust Core · crates/dodo-core

### src/edit.rs

현재 `Command::Chamfer`는 ID가 같으면 즉시 거절한다. `fillet_lines`와 `fillet_corner`의 분기 구조를 따라 단일 외곽 편집을 추가한다.

```rust
pub fn chamfer_corner(g: &Geometry, pick_a: Vec2, pick_b: Vec2, distance: f64) -> Result<Geometry>
```

1. 유한한 거리 ≥ 0, 유효한 선택점, Rectangle 또는 Polyline을 요구한다. `segments()` 길이가 2 미만이면 나머지 연산 전에 실패한다. 두 점 각각에 `nearest_segment`를 적용해 실패를 전파한다. 곡선까지 포함해 가장 가까운 변을 찾은 뒤 직선 여부를 판정한다. 곡선을 탭했을 때 옆 직선으로 대체하지 않는다.
2. 경로 진행 순으로 인접한 서로 다른 두 변을 정렬한다. 역순 선택을 허용하고 마지막→첫 변은 닫힌 경로만 허용한다. 두 변 모두 `Seg::Line`이어야 한다. 공통 꼭짓점 P, 직전 A, 다음 B에 대해 퇴화·평행·일직선을 거절한다. 정규화 전 길이와 유한성을 검사하고 각도 허용차는 기존 모깎기와 공유한다.
3. 0 mm도 위 검증을 거친다. 같은 경로라면 원래 꼭짓점과 객체 종류를 유지해 `g.clone()`을 반환한다. 독립 직선은 기존 `chamfer`가 교점에 결합하고 link는 None이다.
4. 양수 d에서 `d + EPS >= min(|A−P|, |B−P|)`이면 거절한다. 아니면 `U = P + normalize(A−P) × d`, `V = P + normalize(B−P) × d`다. `Geometry::from_path(&segs, closed)`의 공통 정점 j를 U, V 순으로 치환한다. 두 새 bulge는 0이며 나머지 bulge·방향·닫힘을 보존한다. j=0도 동일하다. 사각형은 닫힌 5정점 Polyline이 된다.
5. `first == second`이면 editable 확인 후 위 함수를 호출한다. 결과가 달라졌을 때만 `self.replace(before, geometry)`를 한 번 호출한다. replace 자체는 동일성 검사를 하지 않는다. ID·레이어·보조선 속성을 유지하고 별도 연결 엔티티를 만들지 않는다. 다른 ID는 기존 두 Line용 `chamfer`와 link 생성 및 두 update를 같은 트랜잭션에 둔다. 실패 시 변경·새 ID·이력이 없어야 한다.

미리보기와 실행은 같은 순수 계산을 사용한다. 예를 들어 `preview_chamfer`와 `preview_fillet`에 첫 형상·두 선택점·선택적 둘째 형상(동일 ID이면 None)·수치를 전달하고 새 연결 형상 Option<Geometry>와 절단점·접점을 돌려준다. 동일 여부는 ID로 판단한다. 독립 직선은 ChamferResult.link/cuts 또는 fillet_lines의 세 번째 결과, 한 경로는 정점 치환 직전의 U–V 또는 fillet_arc의 Seg를 쓴다. 0 mm는 점 하나만 반환한다. 기존 호가 섞인 경로에서 첫 호를 임의로 추출하지 않는다. 호버마다 문서 복제·명령 실행·이력 추가를 하지 않는다.

### 경계 처리와 할당 비용

| 파일 | 구현 및 완료 조건 |
|---|---|
| src/history.rs | put_layer의 삽입은 `layers.insert(index.min(layers.len()), layer.clone())`, 삭제는 `if index < layers.len() { layers.remove(index); }`로 제한한다. 빈 목록·len·usize::MAX·비정상 역재생에서도 인덱스 패닉이 없고 정상 Undo/Redo 순서를 유지한다. |
| src/extrude.rs | Mesh::is_watertight()의 ids·welded는 positions.len(), edges는 indices.len()에 근거해 HashMap/Vec::with_capacity를 쓴다. chain()의 nodes·points·links는 paths.len().saturating_mul(2), ends는 경로 수를 기준으로 예약한다. 정확한 길이를 아는 collect는 중복 버퍼를 만들지 않는다. 과도한 선예약 여부와 기존 용접·폐합 판정을 대형 입력에서 비교한다. |
| src/dwg_io/convert.rs | `rows.checked_mul(columns).unwrap_or(usize::MAX)`를 `rows.saturating_mul(columns)`로 바꾼다. 배열 셀 한도 검사를 유지한다. |
| tests/dwg_import.rs | `fn layer_of(doc: &Document, g: impl Fn(&Geometry) -> bool) -> &dodo_core::Layer`로 불필요한 수명 'a를 제거한다. |

## 2. Rust Renderer · crates/dodo-render/src/renderer.rs

`upload_mesh()`는 vertices와 edges 모두 Vec<[Vec3; 2]>를 만든 뒤 raw에서 Vec<f32> 전체를 다시 만든다. 두 경로 모두 처음부터 `Vec<[[f32; 3]; 2]>`로 수집한다. 정점은 `[local(p).to_array(), n.to_array()]`, 모서리는 `e.map(|p| local(p).to_array())`로 구성한다. 각각 `bytemuck::cast_slice(&vertices)`, `bytemuck::cast_slice(&edges)`를 buffer에 직접 넘기고 raw를 없앤다. 대안은 아래와 같다.

```rust
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PosNormal { pos: [f32; 3], normal: [f32; 3] }
```

기존 f64 중심 차감 후 f32 변환, 법선 순서, 24바이트 간격과 오프셋 0/12, 인덱스·모서리 수, mesh_revision을 유지한다. 정점과 모서리 각각의 바이트를 이전 평탄화 결과와 비교한다. 큰 좌표의 모델·빈 메시·조명·윤곽선도 확인한다.

## 3. Rust Android Bridge · crates/dodo-android-bridge/src

### session.rs · Session::solid()

현재 전체 돌출 실패 시 Solid에 선택이 포함된다. 선택이 달라질 때마다 전체 도면까지 다시 돌출하는 것이 병목이다. 다음 순서로 분리한다.

1. `key = (self.document_serial, self.editor.history().position())`로 독립적인 `whole_solid` 한 항목을 관리한다. 키가 바뀐 경우에만 `extrude_document(doc, None)`을 호출한다. **성공과 오류 모두 캐시**한다. 전체 성공 시 선택과 무관하게 같은 메시·revision을 참조한다. 큰 메시를 복제하지 말고 참조 또는 공유 소유권을 사용한다.
2. 전체 실패 때만 아래 표를 적용한다. 선택 결과 캐시는 문서 키·선택 ID 목록·계산 허용 여부를 구분한다. 같은 입력에서 성공과 실패를 모두 재사용하고 선택 실패 시 기존 전체 오류를 반환한다. 선택 변경만으로 전체 돌출을 호출하는 횟수는 처음 채운 뒤 **0회**다.

| 조건 | 선택 돌출 |
|---|---|
| 선택 없음 | 전체 오류 반환. `Some(&[])` 호출 0회 |
| Mode::Plan 화면 채움, 1~256개 | 선택 단면 시도 |
| Mode::Plan 화면 채움, 257개 이상 | 채움 생략. 이전 profile 제거, 선택과 윤곽은 유지 |
| Mode::Solid 또는 명시적 STL 내보내기, 1개 이상 | 개수 제한 없이 전체 선택 시도 |

3. 기존 `with_frame`의 MAX_PLAN_FILL_ENTITIES(5,000) 제한을 유지한다. 제한 초과 시 이전 self.solid에서 profile을 꺼내 그리지 않는다. 생략 상태를 실제 실패로 저장하지 않는다. 2D→3D→2D, 2D에서 export_stl(), 맞춤과 렌더 호출이 같은 정책을 쓰도록 계산 목적을 명시한다.
4. 문서 교체·새 문서·이력 변경에서 두 캐시의 유효성을 함께 확인한다. 실행 취소 후 분기 편집, 같은 이력 위치의 다른 문서, 높이 변경도 검사한다. 새 메시에는 새 revision을 주고 동일 결과의 반복 프레임에서는 GPU 재업로드를 유발하지 않는다.

### session.rs · commit_pick(), overlay(), hud()

- 두 도구의 첫 클릭은 편집 가능한 Line·Polyline·Rectangle의 직선 변만 허용한다. 주석·원·호·곡선 변·잠김·빈 곳은 오류 후 picks가 비어 있어야 한다. 첫 성공 때만 `(first, pick_first)`를 넣는다.
- 현재 Fillet의 execute 전 `self.picks.clear()`를 제거한다. 둘째 hit 실패, 기하 오류, 수치 오류 모두 첫 선택과 마지막 유효 수치를 유지한다. 성공 후에만 clear와 확인 진동을 한 번 실행한다. 명시적 취소·도구 전환·문서 교체 때는 이전 표식도 정리한다.
- overlay에서 첫 선택 표식을 후보 유무와 독립적으로 그린다. 현재 aim.point와 hover ID를 쓰되 hover가 없으면 현재 조준점의 pick을 사용한다. 오래된 hover나 조준점이 없는 프레임에서 이전 결과를 재사용하지 않는다. 기존 `first != id` 조건을 없애고 동일 ID는 이웃 변 검사를 거친다. 유효한 새 선·원호만 `Overlay.preview`에, 절단점·접점은 markers에 추가한다. 오류는 첫 표식만 남기며 경고·진동을 일으키지 않는다. 연장의 extension과 분리한다.
- hud()의 기본 length 분기를 두 도구로 확대한다. `self.length.unwrap_or(DEFAULT_CORNER_MM)`와 동일하게 5 mm를 표시한다. pending은 picks와 동기화한다. 기존 length 입력에서 Chamfer만 0을 허용하고 변경 시 후보를 다시 계산한다.
- `session/actions.rs`는 `match *current`와 참조 접두사 없는 Geometry 패턴으로 match_ref_pats를 해결한다. 소유 데이터는 필요하면 ref로 빌린다.

## 4. Android

### 키와 대화상자

- `ui/input/CadKeyboardShortcuts.kt`의 allowed() 맨 위에서 failed·opening·placingText 및 기존 가드를 유지하고 settingsOpen, confirmingDiscard, confirmingDraft, arrayOpen, hud.textPrompt != null, detailsOpen 중 하나라도 참이면 모든 CadShortcut에 false를 반환한다. typing·PDF 예외보다 먼저 검사한다.
- `MainActivity.kt`의 경고 상세는 현재 rememberSaveable의 지역 목록이다. `detailsOpen = details.isNotEmpty()`를 단일 상태로 공유해 Activity.onKeyDown과 Compose.onPreviewKeyEvent 양쪽에서 도면 디스패치 전에 확인한다. 예를 들어 목록을 ViewModel의 복원 가능한 상태로 올려 표시와 차단이 같은 값을 읽게 한다. 닫기·외부 취소·회전 시 동기화한다. 상위 BackHandler도 모달 중에는 비활성화한다.
- 도면 명령을 거부해도 창 내부 입력은 처리한다. Esc는 최상위 Dialog의 onDismissRequest 또는 동일한 취소 경로에서 소비한다. 반복 KeyDown·KeyUp·중복 전달로 아래 창이 닫히지 않게 한다. 미저장·초안 확인에서 Esc는 파기를 승인하지 않는다.
- `viewmodel/CadViewModel.kt`의 CadUiState.canGoBack에 독립 OR 조건 `draftDirty`를 넣는다. back()의 기존 첫 분기 `guardDraft { back() }`를 유지한다. 고정 도크에서 다른 조건이 모두 거짓인 상태도 포함한다. 계속 편집은 보류 동작을 폐기하고 변경 취소는 초안을 비운 뒤 보류 동작을 한 번만 실행한다.

### 자동 저장과 복구

1. `CadViewModel.autosave()`의 외부 s로 저장할 리비전이나 메타데이터를 결정하지 않는다. 큐에 대기 중인 편집도 반영하도록 중복 판정을 commands 안으로 옮긴다. ready·autosaveBlocked·설정 상태를 재확인하고 같은 직렬 작업에서 `native.exportDocument()` 직후 `CadJson.hud(native.hudJson())?.docRevision`과 최신 `mutableState.value`를 얻는다. 중간에 다른 명령이 끼어들지 않게 한다.
2. 내보내기 실패·HUD 해석 실패·빈 리비전·자동 저장 해제·보호 상태에서는 쓰지 않는다. 최신 title과 savedRevision을 사용해 `KEY_TITLE = latest.title`, `KEY_DIRTY = latest.savedRevision.isNotEmpty() && revision != latest.savedRevision`으로 기존 dirty 규칙을 지킨다. 같은 리비전에서 수동 저장으로 제목·dirty만 바뀌면 메타데이터의 갱신도 확인한다.
3. AtomicFile의 startWrite → write → finishWrite 성공 후 두 키를 함께 기록하고 마지막에 `autosavedRevision = revision`을 반영한다. 쓰기 실패 시 failWrite 후 이전 메타데이터를 유지하고 재시도를 허용한다. 파일과 환경설정은 별도 저장소이므로 두 쓰기 사이의 실패도 테스트한다.
4. `viewmodel/AutosaveRecovery.kt`의 recover()는 read() 전에 file과 `.bak` 양쪽을 검사한다. 둘 다 없으면 Missing, 어느 하나라도 `> MAX_DRAWING_BYTES`(128 MiB, 134,217,728바이트)이면 read·load·이동 없이 즉시 Protected다. 정확히 한도인 경우는 허용한다. 크기·접근 확인 실패도 Protected로 처리한다. readFully가 백업을 원본으로 바꿀 수 있으므로 검사 순서를 지킨다.
5. 기존 손상 판정(DXF_IO 및 크기 조건)을 통과한 경우에만 moveAside()를 실행한다. 읽기 후 경로를 다시 조사해 file이 없으면 .bak 단독도 격리한다. 원본과 남은 .bak·.new를 각각 충돌하지 않는 이름으로 같은 디렉터리에 이동한다. 기존 격리본을 삭제·덮어쓰지 않는다. 주 사본 이동과 잔여물 처리가 모두 성공해야 Quarantined다. 일부 실패 시 이동한 사본도 보존하고 Protected로 저장을 막는다.
6. restore()에서 Protected는 세션 동안 autosaveBlocked를 유지하고 보호 안내를 한 번 보낸다. Restored만 KEY_TITLE과 KEY_DIRTY로 제목·savedRevision을 복원한다. Quarantined 후 다음 저장·재시작에서 오래된 백업이 되살아나지 않아야 한다.

### 초안과 안내

- `viewmodel/CadActions.kt`의 ArrayDraft.restore(saved)는 size < 2면 ArrayDraft()를 반환한다. 두 불리언은 toBooleanStrictOrNull과 필드별 기본값을 쓰고 이후 완전한 이름·값 쌍만 읽는다. ArrayField.entries에서 이름을 찾아 모르는 이름·홀수 꼬리는 건너뛴다. 유효한 다른 항목과 편집 중인 문자열은 보존한다.
- `ui/components/SettingsDialog.kt`의 DraftSaver는 첫 9개 직접 인덱싱·강제 캐스팅을 제거한다. 13개 저장 항목 각각 getOrNull·안전한 타입 확인·기존 설정 허용값 검증을 적용한다. 구버전 9개 목록의 PDF 설정은 기본값을 쓰고 잘못된 항목만 기본값으로 대체한다.
- `ui/components/CadLabels.kt`의 HudState.guide에 Fillet 분기를 넣고 `res/values/strings.xml`에 [UX 명세의 네 문구](../design/STABILITY_OPTIMIZATION_SPEC_V9.md#1-두-변으로-모서리-편집)를 그대로 둔다. N은 %1$s로 치환한다. Int? 리소스 ID만 반환하는 현재 구조에서는 `PrecisionHud.kt`의 화면 Text와 접근성 알림 두 곳에 동일한 포맷 함수를 적용한다. dimensionValue를 읽고 기본값은 5로 표시한다. 다른 도구는 인수 없이 유지한다.

## 5. 검증과 인수 조건

| 대상 | 재현 및 기대 결과 |
|---|---|
| Rust 편집 | 40 × 20 사각형의 (40, 0)에서 5 mm → (35, 0), (40, 5), 닫힌 5정점 한 객체. 역순·회전·닫힘 경계·열린 폴리선·선택 밖 원호 보존, 0 mm 불변, 독립 직선 0 mm 교점, 20 mm 이상·음수·NaN·곡선·비이웃 거절. Undo/Redo 한 번씩 ID와 전체 기하 비교 |
| 브리지 입력 | 두 도구 × 독립 직선/동일 외곽에서 preview의 끝점·호 방향과 실제 결과 비교. 첫 실패 picks 0, 둘째 실패 1, 이탈·과거리 시 결과 0, 수치 수정 후 재시도 성공 시 picks 0. 호버 전후 docRevision 불변 |
| 브리지 성능 | 세션별 테스트 카운터로 None과 Some 호출 분리. 전체가 실패하는 열린 도면과 DWG에서 최초 None 1회 후 선택 변경 100회 동안 추가 0회. 빈 선택 Some 0회, 256개 시도, 257개 2D 생략 → 같은 선택 3D 시도 → 2D 잔상 없음. 전체 성공·문서 교체·편집·Undo/Redo·5,001개도 별도 확인 |
| KeyboardShortcutsTest | 각 모달 단독 및 중첩 × Undo·Redo·Delete·Fit·모든 도구·2/3·G·Ctrl/Meta+A·Back·설정·키패드 전부 차단. 각 명령이 원래 활성인 대조 상태로 검사. 두 입력 경로와 고정 도크 초안의 Esc·시스템 뒤로 가기, 회전 후 상세창은 계측으로 추가 검증 |
| AutosaveRecoveryTest | 희소 파일로 원본·백업 각각 한도+1에서 read/load 0회와 Protected, 정확한 한도는 가짜 reader로 확인. .bak 단독 손상, 세 파일 동시 존재, 격리 이름 충돌·부분 실패, 다음 정상 저장 검증 |
| ViewModel 테스트 | commands 대기 중 제목·문서·저장 기준 변경 후 내보낸 바이트와 리비전·두 키·재시작 상태 일치. HUD 실패·저장 해제·쓰기 실패 시 잘못된 완료 표시 없음 |
| PropertiesActionTest 및 설정 테스트 | 빈 목록·한 항목·홀수 꼬리·미지 필드와 정상 쌍 혼합, DraftSaver 길이·타입 오류와 구버전 복원. 예외 없이 유효값 유지 |
| 렌더·접근성 | 큰 메시 할당량과 전후 프레임 지연을 같은 입력·기기에서 비교. 320/360/412dp·낮은 가로 화면·태블릿 도크에서 48dp, 큰 글꼴, 키보드, 펜·터치, TalkBack의 단계별 단일 알림 확인 |

루트에서 아래 순서로 검증한다. Rust 1.99의 Clippy 경고를 허용 속성으로 숨기지 않는다. Android 계측 전 네이티브 라이브러리를 갱신한다.

```sh
rustc --version
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
./scripts/build-android-rust.sh
cd android
./gradlew :app:testDebugUnitTest :app:lintDebug :app:assembleDebug
./gradlew :app:connectedDebugAndroidTest
```

Rust 등록 테스트와 NativeBridgeTest에서 29개 전부의 기존 순서·서명과 실제 호출을 확인한다. 빌드와 계측 성공을 별도로 기록한다. README.md에는 v0.9.0 수정·최적화·안정화 내역, JNI v1.5 유지, 실제 실행한 최신 테스트 수를 계층별로 반영한다. 중복 실행을 합산하지 않는다. 완료 보고에는 변경 파일, 보존 파일 비교, 명령별 통과·실패·건너뜀, 호출 횟수와 전후 측정값, 기기와 미검증 사유를 남긴다.
