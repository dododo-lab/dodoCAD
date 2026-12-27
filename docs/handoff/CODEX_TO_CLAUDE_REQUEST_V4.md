# Codex → Claude | dodoCAD v0.4 구현 요청

v0.3의 작업 화면과 데이터 호환성을 유지하면서 런처, 콜드 런치 모션, 2D 벡터 PDF 내보내기를 구현해 주세요. 이 문서는 구현 의뢰이며 현재 산출물은 디자인과 웹 시안이다. [브랜드·모션·인쇄 기준](../design/BRAND_AND_MOTION_SPEC.md)의 좌표, 시간표, 색상표와 아래 수용 기준을 함께 적용한다.

## 1. Android 아이콘과 실행

1. android/app/src/main/res/drawable/ic_launcher_foreground.xml을 기준서의 XML 전체로 교체한다. [원본 마크](../design/brand/dodocad_logo_mark.svg)의 7개 경로, 108 dp와 viewport 108, 중심 (54,54) 반경 33을 유지한다. 기존 adaptive-icon의 canvas 배경과 monochrome 참조를 보존한다. [512판](../design/brand/dodocad_logo.svg)은 배포용이다. 원형·둥근 사각형·스쿼클·테마 단색, 48 dp에서 확인한다.
2. com.dodocad.app.ui.components에 LaunchSplashOverlay.kt를 추가한다. MainActivity의 DodoCadTheme 안에서 Box에 CadScreen과 조건부 오버레이를 순서대로 배치한다. 프로세스 한 번의 AtomicBoolean 게이트는 onCreate에서 소비한다. 복원 여부와 배율을 확인하고 재구성으로 재시작하지 않는다. 시스템 시작 배경 #0F141B를 유지하고 별도 Activity나 인위적 대기를 추가하지 않는다.
3. Canvas + PathMeasure + Animatable 단일 시계로 0–220 ms 격자, 150–620 ms Do와 코어, 520–820 ms CAD·워드마크, 820–1100 ms 전체 페이드를 겹친다. 기준서의 이징과 좌표를 따른다. 정적 경로·브러시·텍스트 측정값은 캐시한다. 매 프레임 뷰모델 상태 변경이나 Surface 재생성을 피한다.
4. 탭 즉시 종료, 배율 0 생략, 회전·백그라운드 복귀 재생 금지, 초기화 실패 화면 즉시 노출을 검증한다. SurfaceView가 오버레이 위로 올라오지 않게 하고 스킵 탭으로 도면을 편집하지 않게 한다. 60 Hz에서 첫 present 시각과 페이드 구간 프레임 시간을 기록한다. 웹 참고 화면은 design_preview/index.html의 ‘모션 미리보기’다.

## 2. crates/dodo-core/src/pdf_io.rs

lib.rs에 모듈을 공개하고 다음 API를 추가한다. dxf_io와 같은 경고 전달 방식으로 처리한다.

```rust
pub fn export(doc: &Document) -> crate::Result<(Vec<u8>, Vec<String>)>
```

### 페이지와 축척

- doc.entities()에서 doc.is_visible(e)를 통과한 항목만 수집한다. 잠긴 표시 레이어와 표시 construction은 포함한다. 숨긴 레이어는 범위·수량·경고에서도 제외한다. 3D 모드도 원본 2D를 내보낸다. 레이어 수는 doc.layers() 중 visible인 수이며 빈 표시 레이어도 포함한다.
- f64 모델 mm에서 원호 극점, 회전된 글자 네 모서리, 치수 라벨과 보조선까지 범위를 계산한다. 기본 방향은 폭 > 높이일 때 가로, 동률·빈 도면은 세로다. 종이 W×H는 297×210 또는 210×297 mm다. 좌하단 원점과 +Y 위를 유지한다.
- 12 mm 안쪽에 0.35 mm 외곽 실선, 우하단 104×24 mm 표제란을 만든다. 기준서의 2행 칸 좌표대로 도면명·dodoCAD·1:X·mm·Layers·Entities를 채운다. 종이 작도 상자는 (18,42)에서 (W−18,H−18)까지다. 사용 폭 U=W−36, 높이 V=H−60이다.
- 확대 없이 X=max(1, 폭/U, 높이/V)를 소수 셋째 자리까지 올림한다. 0폭·0높이는 해당 비율을 0으로 둔다. 종이 고정 크기 주석과 선폭이 넘치면 해당 여유를 U,V에서 빼고 다시 계산한다. 실제 잉크 범위를 재검사해 잘림과 표제란 침범을 막는다. 고정 크기 라벨 자체가 너무 길면 줄바꿈 또는 축소 후 재측정한다. 표제란은 같은 X의 끝 0과 불필요한 소수점을 제거한다.
- k=72/25.4, 모델 중심 C, 종이 상자 중심 P=(W/2,H/2+12)일 때 좌표는 k·(P+(p−C)/X) pt다. 비대칭 주석은 최종 잉크 범위 중심을 P에 재정렬한다. 좌표를 직접 변환해 대시·선폭에는 X가 적용되지 않게 한다. 빈 도면도 1:1 프레임과 표제란을 출력한다.

### 벡터 출력

- 기준서의 8색 매핑을 우선하고 그 외 Y′>100이면 RGB를 100/Y′배 한다. RG/rg, w를 설정하고 Continuous는 [] 0 d, Center는 [6 3 1.5 3] 0 d, Hidden은 [4 3] 0 d로 지정한다. 엔티티마다 q/Q로 격리한다. 표제란과 화살촉은 대시를 초기화한다.
- Line·Rectangle·Polyline·Arc·Circle은 Geometry::segments()로 분해한다. 직선은 m/l, 닫힌 경로는 h, 엔티티별 연속 경로를 S로 끝내 대시 위상을 보존한다. 마지막 bulge, 음수 bulge, 회전 사각형을 포함한다. Text와 Dimension은 별도 처리한다.
- 원은 4분원 4개, 호는 부호 있는 sweep을 ceil(abs(sweep)/(π/2))등분한다. 0각은 생략한다. 한 구간 a→b에 u(t)=(cos t,sin t), v(t)=(-sin t,cos t), P(t)=center+r·u(t), h=4r/3·tan((b−a)/4)로 둔다. P(a)에서 시작해 P(a)+h·v(a), P(b)−h·v(b), P(b)를 변환해 c로 쓴다. 90° 계수는 약 0.55228475다. 역방향 접선 부호를 유지한다.
- Dimension은 segments()의 선과 호에 dimension_label() 결과를 더한다. 사용자 text가 우선이다. Linear는 양 끝 보조선과 오프셋 치수선, Radius는 중심에서 원주, Angular는 양쪽 반경 보조선과 호, Leader는 tip→elbow에 문자 폭만큼 수평 꼬리를 추가한다. 선형·각도는 양 끝, 반경은 edge, 지시선은 tip에 접선 또는 선 방향으로 길이 2.5, 폭 1 mm의 삼각형을 h f로 채운다. 짧은 치수는 화살표를 외부로 돌린다. 라벨은 9 pt, 선·호 중점에서 바깥으로 1.5 mm 띄우고 지시선은 꼬리 위에 놓는다.
- Text는 position이 첫 기준선 왼쪽이다. height를 k/X배 해 글자 높이로 쓰고 rotation 라디안의 cos/sin으로 Tm을 만든다. CRLF·CR을 LF로 정규화하고 빈 줄까지 로컬 −Y로 1.3×height씩 이동한다. 각 행을 BT /F1 … Tf … Tm <…> Tj ET로 쓴다. 히트 테스트용 bbox는 그리지 않는다.
- F1은 Type1 Helvetica, WinAnsiEncoding이다. 유니코드를 CP1252로 명시 변환해 Ø=D8, °=B0, ±=B1, ×=D7을 보장한다. 문자열은 바이트 단위 16진수로 기록해 괄호·역슬래시를 보호한다. 한글 등 미지원 문자는 도면명까지 ?로 대체하고 경고를 한 번 반환한다. 임의 UTF-8 바이트 삽입을 금지한다. 한글 보존은 별도 글꼴 임베딩 범위다.

### 파일 구조

순수 Rust로 Vec<u8>에 %PDF-1.4와 개행, 바이너리 주석, 1 Catalog → 2 Pages → 3 Page, 4 Contents, 5 Font를 쓴다. Page에는 Parent, MediaBox [0 0 W·k H·k], Resources의 Font/F1, Contents 참조를 넣는다. 스트림 /Length는 실제 바이트 수다. 객체 시작 오프셋으로 xref 0 6을 만들고 0번 free, 나머지 10자리 오프셋과 5자리 세대 번호, 행당 20바이트를 지킨다. trailer의 /Size 6 /Root 1 0 R, startxref의 xref 시작 위치, %%EOF로 닫는다. 숫자는 소수점 고정 표기, 비유한 값은 오류로 처리한다. 이미지·스크린샷·외부 C 라이브러리·플랫폼 PDF API를 사용하지 않는다.

## 3. JNI v1.2와 Android 저장

- 기존 25개 이름·서명을 유지하고 26번째 인스턴스 메서드만 추가한다. NativeBridge.kt에 다음 선언을 넣는다. JVM 서명은 (J)[B다.

```kotlin
external fun nativeExportPdf(handle: Long): ByteArray?
```

- crates/dodo-android-bridge/src/jni_api.rs의 METHODS에 아래 첫 줄을 추가하고 같은 파일에 함수를 정의한다. 등록 수 테스트를 26으로 바꾸고 v1.1 주석과 계약 문서를 갱신한다.

```rust
[fn native_export_pdf(handle: jlong) -> jbyte[]]

fn native_export_pdf<'l>(env: &mut Env<'l>, _: JObject<'l>, handle: jlong) -> R<JByteArray<'l>> {
    bytes(env, engine::export(handle, |s| s.export_pdf()))
}
```

- session.rs에서 export_dxf처럼 export_pdf(&mut self) → ApiResult<Vec<u8>>를 구현한다. pdf_io::export(self.doc()) 결과의 warnings를 교체한다. 잘못된 핸들·실패는 기존 오류 경로와 null을 사용한다. 성공한 빈 도면은 유효한 바이트 배열이다.
- bridge/CadNativeBridge.kt에 exportPdf()를 연결한다. viewmodel/CadViewModel.kt의 ExportKind에 Pdf("application/pdf", ".pdf")를 추가하고 exportTo 분기와 suggestedName의 확장자 중복을 검사한다. ui/components/TopCadBar.kt와 strings.xml에 file_export_pdf ‘PDF 내보내기’를 추가한다.
- MainActivity의 ExportKind.entries와 CreateDocument(kind.mime)를 재사용한다. 취소 시 쓰지 않는다. 기존 직렬화 경로와 IO 디스패처를 사용하고 SAF 스트림은 use로 닫는다. null·쓰기 실패·권한 오류는 사용자에게 알린다. 저장 성공은 닫기 완료 후 표시하고 경고를 전달한다. 도면명·dirty·revision·실행 취소 이력은 유지한다.

## 4. 수용 기준과 회신

- Rust 기존 125건, Android Unit 기존 26건을 기준으로 유지하고 추가 테스트 수를 구분한다. JNI 26개는 단위 테스트 수와 별개다. 미실행 항목은 통과로 집계하지 않는다.
- 가로·세로·빈 도면·전부 숨김·점과 수직선·멀리 떨어진 숨김 객체·잠긴 레이어·8색 및 임계값 전후를 검사한다. 실제 축척과 표제란, MediaBox, xref 오프셋, 스트림 길이, 대시 전환, 원 c 4개, 270° 호, 양·음 bulge, 치수 4종, 회전 다중행과 네 기호, 대체 경고를 단언한다. PDF 뷰어 두 곳에서 확대와 인쇄 미리보기로 확인한다.
- Android에서 실제 SAF 저장·재열기·취소·실패, 콜드 1회·중간 탭·배율 0·회전·홈 복귀를 확인한다. ARM64 폰과 Pixel Tablet 각각 Vulkan 2D/3D, 회전, 레이어·격자, 태블릿 3열 도크·창 크기 변경·키보드 입력을 회귀 검사한다.
- 기존 Vulkan 단독 우선, 실패 시 GLES 단독 폴백과 limits, Surface 세대 관리, WGSL discard 이전 fwidth, compileSdk 37.1과 arm64-v8a·x86_64를 보존한다. 같은 ANativeWindow에 두 백엔드를 동시에 연결하지 않는다. 경고 억제·새 baseline 없이 Rust 경고와 Lint 오류·경고 모두 0건이어야 한다.

루트에서 실행한다. 연결 테스트는 테스트 기기 한 대씩 연결해 반복한다.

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
./gradlew :app:installDebug
adb shell am start -S -W -n com.dodocad.app/.MainActivity
adb shell dumpsys gfxinfo com.dodocad.app framestats
adb logcat -d | grep -Ei 'dodocad|vulkan|gles|EGL_BAD_ALLOC|SurfaceLost|wgpu|AndroidRuntime'
```

선택 도구가 있으면 저장한 샘플에 qpdf --check sample.pdf, pdfinfo sample.pdf, pdfimages -list sample.pdf를 실행한다. 이미지 객체 0개를 확인한다. 변경 목록, APK 경로, 테스트 수·경고 수, 기기별 GPU 로그와 프레임 기록, 아이콘·모션 캡처, PDF 샘플과 미검증 항목을 회신해 주세요.
