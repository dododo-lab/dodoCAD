# dodoCAD v0.2 · Claude 구현 요청서

Codex 설계 → Claude 커널·렌더러·JNI·Compose 구현. [v1 요청서](CODEX_TO_CLAUDE_REQUEST.md)의 공통 규칙을 유지하고 [UI 스펙](../design/UI_UX_DESIGN_SYSTEM.md#v02-확장-ui-스펙)과 [오프라인 시안](../../design_preview/index.html)을 참고한다. 아래 항목은 구현 후 검증할 기준이다.

## Android 호환성 보호 · 절대 되돌리지 말 것

- `gpu.rs`의 `downlevel_webgl2_defaults`와 Android Vulkan 단독 우선 시도, 실패 시 GL 폴백을 유지한다.
- `scene_3d.wgsl`에 제거한 `@interpolate(linear)`를 다시 넣지 않는다.
- `window.rs`에서 초기화당 `Gpu::new` 호출은 한 번만 유지한다.
- `android/app/build.gradle.kts`의 compileSdk 37.1(`release(37)`, `minorApiLevel = 1`)을 유지한다.
- ARM64 Android 17 에뮬레이터에서 실제 백엔드 로그와 2D → 3D → 오빗 → 화면 회전 → 2D 복귀 화면을 남긴다. Vulkan 경로에서 검은 화면·검증 오류·충돌이 없어야 한다. GL 폴백 검증 여부는 따로 보고한다.

## JNI 계약 v1.1

`com.dodocad.app.NativeBridge` 인스턴스 메서드 총 **25개**. [jni_api.rs](../../crates/dodo-android-bridge/src/jni_api.rs)의 `METHODS`와 Kotlin 선언을 함께 갱신하고 `CadNativeBridge`, 대역, ViewModel과 HUD 파서까지 연결한다. `JNI_OnLoad` 등록 성공과 실제 호출을 확인한다.

```kotlin
// 기존 21개 · 이름, 순서, 타입, 반환 null 허용 여부 유지
external fun nativeCreate(density: Float): Long
external fun nativeDestroy(handle: Long)
external fun nativeOnSurfaceCreated(handle: Long, surface: Surface, generation: Long)
external fun nativeOnSurfaceChanged(handle: Long, generation: Long, widthPx: Int, heightPx: Int, density: Float)
external fun nativeOnSurfaceDestroyed(handle: Long, generation: Long)
external fun nativeRenderFrame(handle: Long, generation: Long, frameTimeNs: Long)
external fun nativeOnTouchEvent(handle: Long, eventJson: String)
external fun nativeSetTool(handle: Long, tool: String)
external fun nativeSubmitDimension(handle: Long, field: String, value: String): String
external fun nativeToggleSnap(handle: Long, kind: String, enabled: Boolean)
external fun nativeUndo(handle: Long)
external fun nativeRedo(handle: Long)
external fun nativeSetViewMode(handle: Long, mode: String)
external fun nativeImportDxf(handle: Long, data: ByteArray): String
external fun nativeExportDxf(handle: Long): ByteArray?
external fun nativeExportStl(handle: Long): ByteArray?
external fun nativeGetHudStateJson(handle: Long): String
external fun nativeGetLayersJson(handle: Long): String
external fun nativeToggleLayer(handle: Long, layerId: Long, property: String, enabled: Boolean): String
external fun nativeExportDocument(handle: Long): ByteArray?
external fun nativeImportDocument(handle: Long, data: ByteArray): String

// 신규 4개
external fun nativeSubmitText(handle: Long, content: String, heightMm: Double, rotationDeg: Double): String
external fun nativeAddLayer(handle: Long, name: String, colorHex: String): String
external fun nativeDeleteLayer(handle: Long, layerId: Long): String
external fun nativeSetGridStep(handle: Long, stepMm: Double): String
```

- Rust에 `jdouble`을 추가한다. `nativeSetTool`에 `"text"`, `"scale"`, `"mirror"`를 추가하고 `nativeSubmitDimension(handle, "scale", "1.5")`로 유한한 양수 배율을 받는다. 기존 값은 모두 유지한다.
- JSON 봉투는 `version: 1`과 `ok/revision/data/warnings/error`를 유지한다. 신규 네 메서드는 성공 시 `data.changed`를 반환한다. 실패 시 `data: null`과 기존 오류 코드·한국어 메시지·필드를 반환한다. 잘못된 핸들, 잘못된 입력, 없는 레이어, 마지막 레이어 삭제는 문서·이력을 바꾸지 않는다.
- `nativeGetHudStateJson`의 `data`에 `gridStepMm: Double`, `textPrompt: {x: Double, y: Double, defaultHeightMm: Double} | null`을 추가한다. 좌표와 높이는 월드 mm다. 이전 응답에 키가 없으면 각각 10.0과 null로 읽는다. 아래는 추가 필드만 발췌했다.

```json
{"gridStepMm":25.0,"textPrompt":{"x":12.5,"y":-8.0,"defaultHeightMm":5.0}}
```

점 확정 시 세션에 삽입점을 저장한다. 제출 성공·도구 전환 시 프롬프트를 비우고 실패 시 재입력을 허용한다. 취소는 `nativeSetTool(handle, "select")`로 처리한다. 프롬프트 없는 제출과 중복 제출을 거부한다. 같은 revision의 HUD와 레이어를 사용한다.

## 기능별 수용 기준

각 항목을 자동 테스트로 추가하고 화면 동작은 기기에서 별도로 확인한다. 편집 한 번은 Undo/Redo 한 건이며 인덱스·선택·렌더 상태도 복원한다.

|기능|통과 조건|
|---|---|
|문자|탭·조준 위치에서 모달이 한 번 열린다. 기본 5.0 mm·0°와 한글 두 줄·높이 7·90°를 각각 배치하고 JSON 재로드 후 삽입점·줄바꿈·높이·각도가 같다. 빈 문자열·비양수 높이·비유한 수·잠긴 레이어는 거부한다.|
|배율|선택 → 기준점 → 수치 또는 거리비 드래그로 같은 결과를 낸다. 기준 (2,3), 점 (4,7), 1.5배 결과는 (5,9)다. 반경·문자 높이도 비례한다. 0·음수·NaN·무한대와 시작 거리 0을 차단한다.|
|대칭|두 점의 축과 고스트를 표시한다. x=2 축에 (5,7)을 반사하면 (−1,7)이다. 호의 진행 방향을 반전하고 폐합을 보존하며 같은 두 점은 재입력한다. 두 변환 모두 취소·다중 터치 전환 시 원본이 유지된다.|
|레이어 추가|8색 각각에 대해 이름과 #RRGGBB가 저장되고 새 ID가 활성화된다. 공백·중복 이름과 잘못된 색을 거부한다.|
|레이어 삭제|마지막 행은 UI와 JNI 양쪽에서 보호한다. 비활성 삭제 시 활성으로, 활성 삭제 시 남은 기본 또는 첫 레이어로 옮긴다. 객체 ID와 총수가 같고 한 번의 Undo/Redo로 소속과 속성이 복원된다.|
|그리드|1/5/10/25/50 mm 각각에서 양·음 좌표 스냅과 2D·3D 격자 원점·간격이 일치한다. 25 mm에서 객체가 없는 (24,−26)은 (25,−25)에 붙는다. 표시·스냅 토글과 독립이며 잘못된 간격은 거부한다.|
|공통 UI|세로·가로·태블릿에서 48dp 터치 영역, IME와 큰 글자, TalkBack 단계·오류·선택 낭독, 햅틱 중복 방지를 확인한다.|

## DXF 가져오기 수용 기준

`dodo-core`에서 아래 유형별 최소 DXF와 오류 입력을 테스트에 포함한다. 부분 손실은 유형·대상·사유를 warnings에 남기고 전체 읽기 실패 시 기존 문서를 유지한다. 근사 오차는 mm 변환 후 검사한다. 기준 시편의 허용 편차는 0.05 mm로 제안한다.

|유형|구현 및 검증|
|---|---|
|INSERT|`drawing.blocks()`에서 블록을 찾는다. 기준점 차감 → 축별 스케일 → 회전 → 삽입점 이동을 합성한다. 행·열 간격은 배열 축과 함께 회전하고 중첩 변환은 부모 좌표계에 합성한다. 2행×3열 90° 변환의 위치와 6개 인스턴스, 같은 블록 재사용을 검사한다. 루트 참조 깊이 1부터 8까지 허용하고 9번째·현재 경로 순환 A→B→A·누락 블록은 경고 후 해당 분기만 건너뛴다.|
|MTEXT|`\P`는 줄바꿈, `\~`는 비분리 공백, `\{`, `\}`, `\\`는 리터럴로 복원한다. 그룹 괄호와 `\f...;`, `\H...;`, `\C...;`, `\W...;`, `\A...;` 등 서식만 제거한다. 혼합 한글·이스케이프·중첩 그룹에서 본문과 행 순서가 하나의 다중행 `Geometry::Text`에 남는다.|
|ELLIPSE|장축 벡터·축비·시작/끝 매개변수로 적응 분할한다. 완전 타원은 중복 끝점 없는 `Polyline { closed: true }`로 양의 높이 돌출에 성공한다. 부분 타원은 양 끝을 유지하고 열어 둔다.|
|SPLINE|차수·매듭·제어점과 가중치를 검증하고 Cox–de Boor B-Spline 기저로 평가해 적응형 `Polyline`을 만든다. 반복 매듭의 0 분모와 마지막 점을 처리한다. 유효하지 않으면 제어점 폴리선과 경고를 반환하고 유효점이 부족하면 경고 후 제외한다.|
|HATCH|Edge와 Polyline 경계 경로를 각각 추출한다. 선·호·bulge 등을 순서대로 연결하고 외곽과 내부 홀을 별도 윤곽으로 유지한다. 외곽 1개와 홀 1개는 닫힌 폴리선 2개가 된다. 채움은 생성하지 않고 연결 불가 경계는 경고한다.|

## 경고 0건 및 테스트 명령

- 비 Android `crates/dodo-render/src/window.rs`의 `unused_imports`, `unused_assignments`를 조건부 import와 초기화 흐름 정리로 해결한다. GPU 재초기화를 추가하지 않는다.
- `AndroidManifest.xml`의 `enableOnBackInvokedCallback` 관련 `UnusedAttribute`는 API 26~32의 기존 뒤로 가기와 API 33 이상 예측 뒤로 가기를 보존하며 정리한다. `PrecisionHud.kt`의 `ModifierParameter`는 첫 선택 인자 `modifier: Modifier = Modifier`와 호출부를 맞춘다. 전역 경고 억제나 기준선 추가로 숨기지 않는다.

저장소 루트에서 실행한다. 코어는 편집·레이어·스냅·DXF, 렌더러는 고스트·격자, 브리지는 JNI 요청·HUD·오류, Android는 Compose와 연결 기기 회귀를 담당한다.

```sh
set -e
cargo fmt --all -- --check
RUSTFLAGS="-D warnings" cargo check --workspace --all-targets
cargo test -p dodo-core
cargo test -p dodo-render
cargo test -p dodo-android-bridge
cargo test --workspace
./scripts/build-android-rust.sh
cd android
./gradlew :app:assembleDebug :app:testDebugUnitTest :app:lintDebug
grep 'errors, .*warnings' app/build/reports/lint-results-debug.txt || cat app/build/reports/lint-results-debug.txt
adb devices -l
./gradlew :app:connectedDebugAndroidTest
```

호스트 컴파일 경고 0건, Lint 보고서 오류·경고 각 0건, 두 ABI 빌드와 테스트 통과를 구분해 보고한다. APK·테스트 건수·Lint 보고서·기기 및 GPU 로그·화면 증빙과 미검증 항목을 함께 회신한다.
