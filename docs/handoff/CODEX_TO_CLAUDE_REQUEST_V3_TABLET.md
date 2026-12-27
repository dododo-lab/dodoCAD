# Claude 구현 요청 · dodoCAD v0.3 태블릿 네이티브

[디자인 시스템 마지막 절](../design/UI_UX_DESIGN_SYSTEM.md)과 [오프라인 시안](../../design_preview/index.html)을 기준으로 Android와 Rust 입력 경로를 구현한다. 이번 설계 산출물에는 네이티브 변경이 없다. [v1.1 계약](CODEX_TO_CLAUDE_REQUEST_V2.md)의 25개 JNI 메서드, 등록·반환 형식, 문서 저장 형식을 유지한다.

## 1. 창과 Surface 수명

`android/app/src/main/AndroidManifest.xml`의 manifest 직속에 아래 두 요소를 추가한다. 기존 touchscreen·Vulkan 선택 선언을 유지한다.

```xml
<supports-screens
    android:smallScreens="true"
    android:normalScreens="true"
    android:largeScreens="true"
    android:xlargeScreens="true"
    android:anyDensity="true"
    android:resizeable="true" />
<uses-feature android:name="android.hardware.faketouch" android:required="false" />
```

기존 `.MainActivity`에 다음 속성을 병합한다. exported, adjustNothing, 런처 필터와 예측 뒤로 가기를 유지한다.

```xml
android:resizeableActivity="true"
android:configChanges="orientation|screenSize|screenLayout|smallestScreenSize|keyboard|keyboardHidden|navigation|uiMode"
```

- [구성 변경 처리](https://developer.android.com/guide/topics/resources/runtime-changes)에 따라 Compose 제약·density·인셋·테마를 다시 읽는다. 방향·종횡비를 제한하지 않는다. 위 선언만으로 프로세스 종료나 시스템의 표면 교체까지 막을 수 없다.
- `MainActivity.kt`에서 레이아웃 분기 바깥에 하나의 안정된 `CadViewportSurface` 자리를 유지한다. 레일과 도크 슬롯의 너비를 바꾸고 창 크기나 탭을 AndroidView의 key로 쓰지 않는다. 기존 전체 화면 Surface 위에 도크만 덮지 않는다.
- `CadViewportSurface.kt`의 실제 surfaceChanged 크기(px)와 density를 현 generation으로 전달한다. 0 크기에서는 렌더를 유예한다. 파괴 시 입력 취소·프레임 중지, 새 표면 생성 후 이전 generation 이벤트 폐기, 첫 유효 크기에서 다시 그린다. 크기 변경마다 문서 handle이나 GPU 장치를 만들지 않는다.
- **수용** 분할 비율 왕복, 회전, 키보드 탈착, uiMode, 폴더블 펼침, DeX 자유 리사이즈 각 10회. 선언한 변경에서 onCreate 중복과 검은 프레임·깜박임·입력 좌표 이동이 없어야 한다. Activity 식별자, generation·크기 로그와 녹화로 확인한다. 실제 재생성 시에는 별도로 문서 복구와 Surface 재연결을 검증한다.

## 2. 배치 계약

루트 BoxWithConstraints의 W=maxWidth, H=maxHeight(dp). 아래 순서로 평가하며 도크 폭과 인셋을 차감한 값으로 재분류하지 않는다.

|우선순위|조건|구현과 수용 기준|
|---|---|---|
|1 Compact Landscape|H < 480|기존 상단 48, 하단 48+48, 우측 280 오버레이 유지|
|2 Phone|W < 600|기존 상단 56, 하단 68+56, 높이 ≤55% 시트 유지. W < 420 이력 메뉴 유지|
|3 Expanded|W ≥ 840 && H ≥ 520|상단 56 아래 Row. TabletToolRail 80 + Box(weight=1f) + 320 또는 0. 하단 툴바 제거|
|4 Medium|600 ≤ W < 840 && H ≥ 480 또는 W ≥ 840 && 480 ≤ H < 520|상단 56, 중앙 정렬 BottomThumbToolbar 68+56, 우측 300 오버레이. 뒤쪽 터치 차단|

- **경계 테스트** 900×479 → Compact, 599×480 → Phone, 600×480·839×520·840×519 → Medium, 840×520 → Expanded. 1280×800·1600×900도 검사한다. 기존 폰 세로·가로 동일 조건 스크린샷과 조작 결과를 v0.2와 비교한다.
- **레일** `ui/components/TabletToolRail.kt`에 Draw / Edit / Measure / 3D 고정 탭과 독립 세로 스크롤 명령을 둔다. 기존 CadTool 목록·선택·비활성 조건을 공유한다. 520dp 높이에서도 Edit 마지막 삭제까지 접근 가능해야 한다.
- **상단** `TopCadBar.kt`에 파일 → 도면명·미저장 → 2D/3D → Undo/Redo → 펜 전용 → 스냅·격자 → 인스펙터를 배치한다. 두 태블릿 유형에서 이력과 펜은 항상 한 번에 접근한다. 파일 메뉴와 동일한 state.penOnly, setPenOnly를 사용한다. 손가락 작도 차단, 두 손가락 탐색, 펜촉 작도, 마우스 입력과 설정 재실행 복원을 확인한다.
- **인스펙터** CadPanel.Layers / Keypad / None과 마지막 열린 탭을 구분한다. 현재 selectTool·selectTab의 closePanel 호출을 Expanded에서 분리한다. 접기 → 재개, 도구 변경, 창 전환 시 탭·입력 초안을 유지한다. 레이어 보기·잠금·추가·삭제·Undo와 키패드 Enter 1회 처리를 검사한다. Medium은 바깥 탭을 닫기에만 사용한다.
- **뷰포트** 840dp 무인셋에서 도크 개폐 시 폭 440 ↔ 760dp. 가시 중앙의 월드 좌표와 사용자 줌을 유지한다. Surface, CrosshairLoupeOverlay, PrecisionHud, 맞춤·입력 버튼을 같은 Box 기준으로 배치한다. 로컬 px에 레일이나 인셋을 다시 빼지 않는다. 도크가 HUD·도면 중심·버튼을 덮지 않아야 한다.
- **3D** 두 태블릿에서 기존 HeightSlider를 하단 중앙 16dp 여백으로 한 번만 표시한다. 높이 18.00 mm → 키패드 42 → 슬라이더 변경 시 값·모델 동기화, 2D 복귀 시 카메라·선택 복원을 확인한다.
- **접근성** 48×48dp 이상 독립 타깃, 200% 글꼴, 키보드 순회와 초점 복귀, TalkBack 선택·잠금·펜·높이 단위·접힘 상태, IME와 시스템 안전 영역 비침범을 검사한다.

## 3. TouchEvent 확장

`crates/dodo-android-bridge/src/protocol.rs`의 VERSION은 **1**이다. v1.1도 JSON에는 정수 1을 쓴다. Kotlin 직렬화 모델과 Rust Action::Scroll, TouchEvent, 기존 생성자와 테스트 대역을 함께 갱신한다. nativeOnTouchEvent(handle, eventJson) 시그니처는 유지한다.

```json
{"version":1,"action":"scroll","changedId":-1,"timeNs":123000000,"pointers":[{"id":0,"tool":"mouse","xPx":224.5,"yPx":170.0,"pressure":0}],"scrollY":1.0,"buttonState":0}
```

```json
{"version":1,"action":"move","changedId":-1,"timeNs":125000000,"pointers":[{"id":3,"tool":"stylus","xPx":226,"yPx":174,"pressure":0.3}],"buttonState":32}
```

|필드|계약|
|---|---|
|기존 필수|version u32, action camelCase, changedId i32, timeNs i64, pointers 배열. id i32, tool, xPx/yPx f64, pressure 기본 0 유지|
|scrollY|최상위 선택 f64, #[serde(default)] 0.0. 유한한 세로 축 원값. scroll 외에는 무시|
|buttonState|최상위 선택 u32, #[serde(default)] 0. Kotlin Int 비트를 부호 없이 보존해 JSON 정수로 전달. 포인터별 필드가 아님|

기존 down / pointerDown / move / pointerUp / up / cancel / hover를 그대로 허용한다. **수용** v1·v1.1 무확장 fixture의 결과가 동일하고 알 수 없는 추가 키는 무시한다. 잘못된 타입·범위·비유한 값과 좌표 없는 scroll은 INVALID_EVENT, 다른 정수 버전은 기존처럼 UNSUPPORTED_VERSION 우선이다. 구형 Rust는 새 action을 알 수 없으므로 APK에 동봉한 양쪽 버전을 함께 갱신하고 구형 조합에는 scroll을 보내지 않는다.

### 입력 라우팅과 비트

[Android MotionEvent](https://developer.android.com/reference/android/view/MotionEvent)의 buttonState 전체를 보낸다. 버튼 번호나 actionButton 단일 값으로 대체하지 않는다.

|상수|마스크|동작|
|---|---|---|
|BUTTON_PRIMARY|0x01|기존 선택·작도|
|BUTTON_SECONDARY / BUTTON_TERTIARY|0x02 / 0x04|우측 / 가운데 탐색|
|BUTTON_BACK / BUTTON_FORWARD|0x08 / 0x10|탐색 드래그에서 제외|
|BUTTON_STYLUS_PRIMARY / BUTTON_STYLUS_SECONDARY|0x20 / 0x40|펜 배럴 탐색|

1. CadSurfaceView.onGenericMotionEvent에서 포인터 ACTION_SCROLL을 받아 AXIS_VSCROLL을 소수 그대로 전송한다. changedId=-1, 첫 포인터 위치는 Surface 로컬 px, timeNs는 기존 eventTime 변환을 쓴다. 양수 확대·음수 축소, 0은 무동작이다. 예시 배율은 exp(0.15 × scrollY)다. 기존 줌 한계로 제한하고 커서 아래 월드 점을 고정한다. 3D는 피벗 평면의 점을 기준으로 거리를 조정한다. 처리 후 프레임 요청, 미처리 이벤트는 super로 넘긴다.
2. 마우스·펜의 (buttonState & 0x66) != 0이면 기본 작도보다 우선한다. down 또는 도중 버튼 진입 시 미확정 스트로크를 취소하고 위치를 저장한다. 이후 차분으로 2D 팬·3D 오빗만 한다. BUTTON_PRESS/RELEASE와 touch 중복을 제거하고 버튼을 먼저 놓아도 up까지 확정 금지다. up/cancel·포커스 상실·표면 파괴 시 해제한다.
3. API 24+ 마우스·스타일러스 hover에 PointerIcon.TYPE_CROSSHAIR를 적용한다. hover는 기존 미리보기만 갱신한다. 손가락 오프셋·펜 지연 처리·손바닥 취소·핀치 동작을 보존한다.
4. **수용** ±1 및 ±0.25 스크롤, 0, 줌 한계, 0x02/04/20/40 각각과 0x03 조합, 버튼 선해제·cancel을 검사한다. 확대 전후 기준점 오차 ≤1px, 탐색으로 객체·선택·Undo 건수 변화 0, 다음 일반 입력 정상 여부를 확인한다.

## 4. CadKeyboardShortcuts.kt

창 루트에서 하드웨어 KeyDown 최초 1회만 기존 ViewModel 명령에 연결한다. repeatCount > 0, KeyUp, 미정 조합은 중복 실행하지 않는다. 모달·textPrompt·레이어명 등 텍스트 편집 중에는 CAD 단축키를 모두 비활성화한다. 숫자 입력에 초점이 있으면 숫자·삭제·Tab·Enter를 우선 처리한다. 처리하지 않은 키는 전달한다.

|키|명령과 수용 기준|
|---|---|
|Ctrl+Z / Meta+Z|Undo 1건|
|Ctrl+Shift+Z / Meta+Shift+Z / Ctrl+Y|Redo 1건. Shift 조합을 먼저 검사|
|Esc|팝오버부터 닫고 이후 back() 순서로 한 단계만 취소|
|Del / Backspace|KEYCODE_FORWARD_DEL / KEYCODE_DEL. 편집 가능한 선택만 삭제, Undo 복원|
|F|현재 가시 영역에 맞춤|
|2 / 3|setSolid(false / true), 탭 동기화|
|L / P / C / A / R / T|Draw의 선 / 폴리선 / 원 / 호 / 사각형 / 문자|
|M / S|Edit의 이동 / 배율|
|G|SnapKind.Grid만 반전. 격자 표시와 간격 유지|

모든 조합을 한 번씩 실행하고 문자창에서 L·2·3·Backspace·Ctrl+Z가 도면을 변경하지 않는지 확인한다. 비활성 명령 조건은 터치와 동일하다.

## 5. GPU 보존 및 검증

- `gpu.rs`의 Android Vulkan 단독 우선, 어댑터 부재 시 GLES 단독, 하위 호환 limits를 유지한다. 같은 ANativeWindow에 Vulkan과 GL을 동시에 연결하지 않는다.
- `scene_3d.wgsl`의 discard 이전 fwidth 계산과 기존 셰이더 호환 처리를 유지한다. `window.rs`의 장치·표면 구성 실패 시 GLES 단독 1회 폴백과 비 Android 조건부 컴파일을 보존한다.
- `android/app/build.gradle.kts`의 compileSdk **37.1** (release(37), minorApiLevel = 1), arm64-v8a·x86_64를 유지한다. 경고 억제·Lint baseline 추가 없이 Rust 경고 0, Lint 오류·경고 0을 요구한다.

루트에서 실행한다. 연결 테스트는 대상 한 대씩 지정한다. Rust 파서·입력 상태 테스트와 Compose 경계·키 매핑 테스트를 추가해 실제 실행 건수를 확인한다.

```sh
set -e
cargo fmt --all -- --check
RUSTFLAGS="-D warnings" cargo check --workspace --all-targets
RUSTFLAGS="-D warnings" cargo test --workspace
RUSTFLAGS="-D warnings" ./scripts/build-android-rust.sh
cd android
./gradlew :app:assembleDebug :app:testDebugUnitTest :app:lintDebug
cat app/build/reports/lint-results-debug.txt
adb devices -l
./gradlew :app:connectedDebugAndroidTest
adb shell am start -W -n com.dodocad.app/.MainActivity
adb shell dumpsys activity activities | grep com.dodocad.app
adb logcat -d | grep -Ei 'dodocad|vulkan|gles|EGL_BAD_ALLOC|SurfaceLost|wgpu|AndroidRuntime'
```

APK를 직접 설치해야 하면 대상 테스트 기기에서 `./gradlew :app:installDebug` 후 실행한다. ARM64 폰의 Vulkan 2D·3D·회전·레이어·그리드를 재검사한다. Pixel Tablet, Galaxy Tab과 S-Pen, 폴더블, 분할 화면, DeX와 외장 키보드·마우스·트랙패드는 환경별로 구분한다. APK 경로, ABI별 결과, 경고 수, 테스트 건수, 창 dp, GPU 로그, 도크 전후 화면과 리사이즈 녹화를 회신한다. 에뮬레이터·실기기·미검증 항목을 구분한다.
