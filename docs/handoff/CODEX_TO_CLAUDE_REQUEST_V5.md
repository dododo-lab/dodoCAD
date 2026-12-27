# Claude Code 개발 요청서 · dodoCAD v0.5.0

[설계 명세](../design/DWG_AND_SETTINGS_SPEC.md)의 문구·기본값·상태 전이와 [인터랙티브 시안](../../design_preview/index.html)을 기준으로 구현한다. 이 문서는 구현 요청이며 본체 완료 보고가 아니다. 작업 전 git status와 diff를 확인하고 기존 수정은 보존한다.

## 1. 변경 금지 및 버전

- Vulkan 우선·GL 폴백, 선택적 Vulkan manifest 선언과 기존 GPU 호환 처리를 유지한다. WGSL에 `@interpolate(linear)`를 넣지 않는다.
- android/app/build.gradle.kts의 compileSdk 37.1 및 minSdk 26을 유지하고 versionCode = 5, versionName = "0.5.0"으로 변경한다. 태블릿 3열 워크스페이스·폰 레이아웃, 펜 탐색, Do+CAD 모션, PDF 1.4 벡터 출력과 기존 저장 형식을 보존한다.
- DWG는 가져오기 전용이다. DWG 출력 예제는 테스트 데이터용으로만 둔다. 배포·서명·운영 사이트 수정은 범위 밖이다.

## 2. crates/dodo-core

Cargo.toml에 다음을 추가하고 Cargo.lock에서 실제 0.6.9를 확인한다. [acadrust 문서](https://docs.rs/acadrust/0.6.9/acadrust/)와 설치된 소스에서 리더·열거형·오류 타입을 대조한다.

```toml
acadrust = { version = "0.6.9", default-features = false }
```

- DWG 경로는 단일 스레드 순수 Rust로 구현한다. 기본 기능·Rayon·C 라이브러리를 새로 끌어오지 않는다. lib.rs에 dwg_io를 공개하고 src/dxf_io.rs의 `pub(crate) mod curve;`, `pub(crate) mod mtext;`, `pub(crate) fn aci_rgb`로 공유한다. 기존 DXF 결과를 바꾸지 않는다.
- src/dwg_io.rs에 `pub fn is_dwg(data: &[u8]) -> bool`과 `pub fn import(data: &[u8], name: &str) -> Result<(Document, Vec<String>)>`을 둔다. 6바이트 이상 및 AC10 접두사를 검사한다. MAX_INPUT_BYTES, 비정상 헤더·버전·암호화·손상·유한값·메모리 한도를 검사한다. Cursor 기반으로 읽고 CadError::Dwg와 브리지 오류 매핑을 추가한다. 입력 오류로 panic하거나 부분 문서를 설치하지 않는다.
- Model Space의 직접 소유 객체만 순회한다. 비었을 때만 첫 비어 있지 않은 Paper Space 레이아웃 하나를 선택하고 경고한다. 블록 정의·다른 레이아웃을 중복 순회하지 않는다. 지원하지 않는 객체만 있다는 이유로 다른 공간으로 전환하지 않는다.
- INSUNITS에 따라 좌표·반경·문자 높이·배열 간격을 mm로 한 번만 환산한다(in=25.4, ft=304.8, cm=10, m=1000). 무단위는 1배와 경고, 알 수 없는 단위도 별도 안내한다. 회전·비율·bulge는 길이 환산에서 제외한다.
- 레이어 이름·가시성·잠금·선종을 옮긴다. true color 우선, ACI는 aci_rgb, ByLayer는 유효 레이어, ByBlock은 삽입 문맥을 따른다. 블록 내부 0 레이어는 삽입 레이어를 상속한다. 커널이 보존하지 못하는 스타일은 근사하고 요약한다. 활성 레이어·고유 ID·nextId를 검증하고 Document::from_parts로 완성한다.

|원본 엔티티|변환 규칙|
|---|---|
|Line / Circle / Arc|선·원·호 유지. OCS와 반전 시 호 방향을 교정하고 비균일 축척은 곡선 근사|
|LwPolyline / Polyline / Polyline2D / Polyline3D|꼭짓점·폐합·bulge 보존, 3D는 XY 투영 후 Z 손실 경고|
|Ellipse / Spline|curve::ellipse와 curve::Spline::flatten 재사용, 최종 mm 기준 오차 0.01, 분할량 제한|
|Text / MText|위치·높이·회전·줄바꿈 유지. mtext::plain_text로 서식 정리|
|Hatch|외곽과 내부 경계별 폐폴리선. 채움·패턴 손실 경고|
|Insert|블록 기준점 차감 → 축척 → 회전 → 삽입 위치 → 부모 변환. 행·열 배열 포함|
|Dimension|표시 블록을 우선 전개하고 없으면 지원하는 치수의 정의점과 표시문자로 재구성. 중복 출력 금지|
|Solid / Face3D|Solid는 **0-1-3-2** 순서 교정, Face3D는 원래 순서. 중복 끝점 제거 후 폐합|
|Leader|지시선 꼭짓점을 열린 폴리선으로 옮기고 주석 중복 제거|

현재 재귀 경로의 블록 ID로 순환을 판정한다. 형제의 같은 블록 재사용은 허용한다. DXF와 같은 깊이 8, 전체 작업량 1,000,000 한도를 두고 배열 크기 곱셈도 검사한다. 순환·과중첩은 해당 참조만 생략하고 전체 예산 초과 시 안전하게 중단한다. 미지원 종류·건수와 손실 원인을 집계해 명세의 한국어 경고로 반환한다.

`examples/export_dwg_sample.rs`는 출력 경로 인자를 받아 알려진 길이, 레이어, 한글, 블록이 있는 AC1032 샘플을 생성한다. `tests/dwg_import.rs`에서 R2000/2004/2007/2010/2013/2018(AC1015/18/21/24/27/32)을 각기 읽고 생성본의 실제 헤더와 형상·단위·레이어를 단언한다. 쓰기가 지원되지 않는 세대는 출처와 사용 권한이 확인된 독립 표본을 사용한다. 헤더만 바꾼 가짜 표본은 성공 증거에서 제외한다. R12 AC1009, R13·R14, 최신 AC1032 실파일도 별도 확인하고 미확보 세대는 미검증으로 남긴다. 표의 변환·공간 폴백·순환·깊이·암호화·절단·초과 용량을 회귀 테스트한다.

## 3. crates/dodo-android-bridge

- src/session.rs의 `import_dwg(&mut self, data: &[u8]) -> ApiResult`는 import_dxf처럼 임시 문서 생성 → 현재 그리드 간격 승계 → self.open(doc, false) → warnings 교체 순서로 처리한다. 실패 시 이전 세션과 이력을 그대로 둔다.
- src/jni_api.rs의 native_import_dwg와 동적 등록 항목을 native_import_dxf와 같은 방식으로 추가한다. Kotlin `nativeImportDwg(handle: Long, data: ByteArray): String`, JVM `(J[B)Ljava/lang/String;`. 기존 응답 JSON의 성공·오류·경고 계약을 유지한다. **앱 JNI 계약 v1.3, 총 27개**로 주석과 registers_every_contract_method 단언을 갱신한다. JNI_OnLoad의 JNI_VERSION_1_6은 그대로 둔다.
- tests/session.rs는 정상 교체·경고·실패 전후 직렬화 동일성·undo를 확인한다. tests/lifecycle.rs는 준비 전후, 반복 열기, surface 재생성, 종료 후 잘못된 핸들 처리를 검증한다.

## 4. Android 앱

기준 경로는 android/app/src/main/java/com/dodocad/app이다.

- NativeBridge.kt 선언과 CadNativeBridge.kt의 importDwg 래퍼를 함께 추가한다. 기존 핸들 보호·응답 디코딩·명령 직렬화를 재사용한다.
- viewmodel/AppSettings.kt는 명세 표의 불변 값과 읽기·검증·일괄 저장을 담당한다. 기존 SharedPreferences의 haptics, penOnly를 승계한다. 스냅은 안정된 영문 키 집합으로 저장하고 빈 집합과 누락을 구분한다. 범위·타입 오류는 항목별 복구한다. 재설정으로 저장소 전체를 clear하지 않는다.
- viewmodel/CadViewModel.kt에서 ImportKind 강제 분기를 제거하고 `detectImportFormat(ByteArray)`를 순수 함수로 분리한다. readLimited 결과를 DWG → JSON → DXF 순으로 한 번 전달한다. displayName에서 복합 확장자를 먼저 제거한다. 메타데이터 조회 실패가 교체 후 실패로 보이지 않도록 사전에 안전한 이름을 만든다. 기존 warn의 무제한 줄 결합을 요약과 상세 조회로 바꾼다.
- restore 완료 전 외부 파일 열기를 실행하지 않는다. 새 도면 및 복구 없는 시작에 setGridStep·스냅 9개·돌출 높이를 순서대로 적용하고 refresh 후 savedRevision을 설정한다. 비동기 heights 큐의 늦은 반영으로 dirty가 생기지 않게 한다. 복구 시 저장된 dirty와 문서값을 유지한다. autosaveEnabled를 restore 및 autosave 진입과 예약된 기록 직전에 검사한다. AtomicFile과 명시적 저장을 유지한다.
- ui/components/SettingsDialog.kt와 MainActivity.kt에 초안, 적용·취소, 초기화 확인, 시스템 설정 이동을 연결한다. TopCadBar.kt의 TopBarActions·FileMenu, CadIcons.kt의 설정·파일 아이콘과 res/values/strings.xml의 메뉴·경고·접근성 문구를 함께 갱신한다. 모든 터치 영역은 48dp 이상으로 한다.
- PrecisionHud.kt와 CrosshairLoupeOverlay.kt는 동일한 고정 소수점 포매터를 사용한다. 음수 0을 정상화하고 원본 좌표·키패드 정밀도는 유지한다. TextInputDialog.kt는 신규 초안에 설정 높이를 주입하고 rememberSaveable 입력은 유지한다. ui/input/CadKeyboardShortcuts.kt에서 Ctrl+, (KEYCODE_COMMA)를 일반 쉼표보다 먼저 처리한다. 최초 KeyDown만 허용하고 입력 필드·모달·busy 중에는 가로채지 않는다.

### AndroidManifest.xml 및 MainActivity.kt

exported MainActivity에 `android:launchMode="singleTask"`를 적용하고 MAIN/LAUNCHER를 유지한다. 별도 필터마다 ACTION_VIEW, CATEGORY_DEFAULT와 content/file 스킴을 선언한다. [Android data 규칙](https://developer.android.com/guide/topics/manifest/data-element)에 따라 같은 필터의 data가 합쳐지므로 아래 세 그룹을 분리한다.

1. 전용 MIME 필터는 경로 조건 없이 application/acad, application/x-acad, application/autocad, application/x-autocad, application/dwg, application/x-dwg, image/vnd.dwg, image/x-dwg, application/dxf, application/x-dxf, image/vnd.dxf, image/x-dxf를 각각 선언한다.
2. application/octet-stream과 text/plain은 아래 파일명 패턴과 결합한다. application/json은 .dodo.json 경로로만 별도 제한한다. 전체 JSON이나 */*를 경로 제한 없이 등록하지 않는다.
3. MIME이 없을 때도 같은 경로 패턴을 MIME 없는 필터에 선언한다. 다음은 XML 원문 예시다. **pathSuffix 금지**. API 26에서 동작하는 pathPattern을 사용한다.

```xml
<intent-filter>
    <action android:name="android.intent.action.VIEW" />
    <category android:name="android.intent.category.DEFAULT" />
    <data android:scheme="content" android:host="*" />
    <data android:scheme="file" android:host="*" />
    <data android:pathPattern=".*\\.dwg" />
    <data android:pathPattern=".*\\.dxf" />
    <data android:pathPattern=".*\\.dodo\\.json" />
    <data android:pathPattern=".*\\..*\\.dwg" />
</intent-filter>
```

단순 glob은 정규식이 아니다. 각 확장자에 대문자, 추가 점 1~3개 변형을 명시하고 혼합 대소문자·점 많은 이름도 실제 resolver로 확인한다. 숫자 ID만 있는 일반 MIME URI나 host가 없는 file URI는 후보에서 빠질 수 있다. 앱 내부 열기를 대안으로 안내한다. 전달된 URI는 확장자와 관계없이 바이트로 판정한다.

- onCreate와 onNewIntent에서 명세의 단일 요청 처리기를 사용한다. ACTION_VIEW + data + 허용 스킴만 접수하고 읽기 권한을 확인한다. content는 ContentResolver로 읽고 실제 경로를 추측하지 않는다. file은 접근 가능한 사용자 파일만 허용하고 앱 내부 경로를 거부한다. 광범위한 저장소 권한을 추가하지 않는다. ACTION_VIEW에 영구 권한을 가정하지 않는다.
- cold start는 startLaunch 이전에 외부 요청을 기록하고 모션을 생략한다. warm start는 super.onNewIntent 후 접수한다. ViewModel에서 요청 소비와 대기열을 관리하고 setIntent로 소비된 data를 제거한다. 피커 2개와 외부 열기는 같은 discard_title 확인을 정확히 한 번 거친다.
- 앱 설정 버튼은 ACTION_APPLICATION_DETAILS_SETTINGS + package URI → 예외 시 ACTION_MANAGE_DEFAULT_APPS_SETTINGS → 수동 안내 순으로 처리한다. 시스템 설정 복귀 후 자동 재호출하지 않는다.

## 5. 자체 검증과 인수 조건

저장소 루트에서 실행한다. NDK·SDK·cargo-ndk와 연결 기기를 확인하고 단계별 결과와 실패 원인을 기록한다.

```sh
git diff --check
cargo fmt --all -- --check
cargo tree -p acadrust -e features
RUSTFLAGS="-D warnings" cargo check --workspace --all-targets
cargo test -p dodo-core --test dwg_import
cargo test -p dodo-android-bridge --test session --test lifecycle
RUSTFLAGS="-D warnings" cargo test --workspace
cargo run -p dodo-core --example export_dwg_sample -- /tmp/dodo-v5.dwg
head -c 6 /tmp/dodo-v5.dwg
bash scripts/build-android-rust.sh
cd android
./gradlew :app:assembleDebug :app:testDebugUnitTest :app:lintDebug
adb devices -l
./gradlew :app:connectedDebugAndroidTest
```

- AppSettingsTest.kt에서 기본값·기존 키·비정상 값·빈 스냅·상호 배타·저장 왕복·초기화를, FileFormatDetectTest.kt에서 0~5바이트, AC10, 공백 JSON, ASCII/바이너리 DXF, 위장 확장자와 복합 이름을 검사한다.
- NativeBridgeTest.kt에서 실기기 JNI 로드·27개 선언과 등록 대응·정상 DWG·오류 후 기존 문서 유지·PDF 회귀를 검사한다. 호스트 테스트만으로 Android 전용 등록 검증을 대체하지 않는다.
- arm64-v8a와 x86_64 라이브러리 생성, SDK 26 호환 lint, 폰·태블릿 및 낮은 가로 화면, 48dp, 큰 글씨·TalkBack, Ctrl+,와 일반 쉼표를 확인한다. 설정 적용·취소·재실행·백그라운드 저장 ON/OFF와 원본 보존을 검증한다.
- 파일 관리자에서 암시적 VIEW로 후보 노출부터 확인한다. cold/warm, dirty 취소·승인, 회전·복귀·연속 동일 URI·다른 URI, 권한 만료, OS 설정 실패를 확인한다. 명시적 Activity 실행만으로 연결 성공을 판정하지 않는다.
- 완료 보고에 변경 파일, 테스트 통과·실패·미실행 수, 표본 버전별 결과, 기기/API/GPU, 화면 증거와 남은 제한을 구분한다. 검증하지 않은 지원 범위는 완료로 표시하지 않는다.
