# Claude Code 개발 요청 V6 · PDF 영역 출력과 설정

[디자인 명세](../design/PDF_REGION_AND_SETTINGS_SPEC.md)와 [HTML 시안](../../design_preview/index.html)을 기준으로 구현한다. 이 문서는 구현 요청이며 아래 네이티브 변경 및 테스트는 후속 작업이다. 시작 전 작업 트리의 v0.5.2 변경을 확인하고 기존 수정 위에 작업한다.

## 1. Rust Core

`crates/dodo-core/src/pdf_io.rs`의 공개 계약은 다음과 같다.

```rust
pub enum PdfScope { All, Region(Aabb), Selection(Vec<EntityId>) }
pub enum PdfOrientation { Auto, Landscape, Portrait }
pub struct PdfOptions {
    pub title: Option<String>,
    pub scope: PdfScope,
    pub orientation: PdfOrientation,
    pub show_frame: bool,
    pub monochrome: bool,
}
pub fn export_with_options(doc: &Document, options: &PdfOptions)
    -> Result<(Vec<u8>, Vec<String>)>;
```

두 열거형의 Default는 각각 All과 Auto다. PdfOptions의 Default는 필드 순서대로 None, All, Auto, true, false다. bool 파생 기본값으로 도면틀이 사라지지 않게 직접 구현한다. None이면 doc.name을 쓴다.

- `export(doc: &Document) -> Result<(Vec<u8>, Vec<String>)>`와 `export_pdf(doc: &Document, title: &str) -> Vec<u8>`의 시그니처와 동작을 100% 보존한다. 기본 옵션은 기존 PDF 1.4 A4 한 장, 자동 맞춤, 표제란, 색 보정, 경고를 그대로 재현한다. 후자는 제목 재정의와 오류 시 빈 배열 반환까지 유지한다.
- All은 기존 표시 레이어 필터를 사용한다. Selection은 전달된 ID 집합에 포함된 표시 객체만 문서 순서로 한 번씩 수집한다. 입력이 비었거나 유효한 항목이 하나도 남지 않으면 오류다. 둘 다 기존 fit의 주석·선폭을 고려한 반복 맞춤과 잉크 중심 정렬을 유지하고 강제 방향과 여백을 반영한다.
- 모든 범위에서 가로는 297 × 210 mm, 세로는 210 × 297 mm다. 자동은 All·Selection에서 기존 1:1 잉크 크기, Region에서 영역 크기로 판단한다. 폭이 높이보다 1e-6 mm 넘게 크면 가로, 그 외에는 세로다.
- `area(page, show_frame)`은 true일 때 min=(18,42), max=page−(18,18), false일 때 min=(10,10), max=page−(10,10)이다. false이면 frame() 호출과 표제란 글리프 준비를 모두 생략한다.
- monochrome이 true이면 모든 Pen.color를 `INK = [0x17, 0x23, 0x33]`으로 고정한다. 선·채움·치수·한글에도 적용한다. false이면 기존 PRINT_COLORS와 밝기 보정을 그대로 쓴다. 선종류와 종이 위 선폭은 유지한다.

### Region 처리 순서

1. 월드 mm 좌표 네 개, 차이와 중심이 유한하고 min과 max가 정렬됐으며 폭과 높이가 각각 1e-6보다 큰지 검증한다. 잘못된 범위를 전체 도면으로 대체하지 않는다.
2. 표시 객체 중 `e.geometry.bbox().intersects(region)`인 항목을 수집한다. 경계에 걸친 객체도 포함한다. 유효한 빈 공간만 지정했다면 지정한 여백을 그대로 출력한다.
3. 위 규칙으로 방향과 area를 결정한 뒤 `scale = (region.size() / area.size()).max_element().clamp(1e-4, 1e9)`를 쓴다. 기존 ceil_scale이나 잉크 중심 재정렬을 Region에 적용하지 않는다. 표제란에는 s가 1 이상이면 1:s, 1 미만이면 (1/s):1로 표기한다. 예를 들어 0.5는 2:1이다.
4. 월드 점 p의 종이 좌표는 `area.center() + (p - region.center()) / scale`이다. 같은 변환으로 region.min과 region.max를 투영한다. 클립은 투영된 사각형과 area의 교집합이다. 종횡비 차이로 생긴 빈 여백에 주변 객체가 보이지 않아야 한다.
5. 종이 mm를 PT(72/25.4)로 한 번만 변환해 페이지 콘텐츠에 `q x y w h re W n ... Q`를 쓴다. x,y는 왼쪽 아래, w,h는 양의 길이다. 모든 본문 그리기와 한글 Form XObject의 Do 호출까지 클립 안에 넣는다. Q 다음에만 도면틀과 표제란을 그린다. PDF 뷰어에서 경계 바깥에 잉크가 새지 않는지 확인한다. 클리핑은 원본 객체 데이터를 영구 삭제하는 기능이 아니다.
6. v0.5.2의 `pdf_io/glyphs.rs` 벡터 외곽선, 글리프 재사용, 누락 문자 경고와 `dwg_io.rs`, `dxf_io.rs`의 무경고 수정 사항을 100% 보존한다.

## 2. Rust Android Bridge

### 세션과 화면 상태

`crates/dodo-android-bridge/src/session.rs`에 Tool::PdfArea를 추가한다. ID는 `"pdfArea"`, Tool::ALL은 23개에서 **24개**가 된다. 파일 메뉴 전용으로 두고 일반 작도 도구 목록에는 노출하지 않는다.

- 진입 시 이전 도구·모드는 Android가 기억한다. Solid면 Plan으로 전환한다. `pdf_region: Option<Aabb>`와 임시 점을 비운다. 같은 도구를 다시 설정해도 초기화해야 ‘다시 지정’이 동작한다. 도구 이탈·문서 교체 시에도 지운다.
- press/move/release에서 한 손가락 드래그 또는 두 점 탭을 구분한다. 기존 이동 임계값을 쓰고 화면 좌표를 월드로 역투영한 뒤 양 축을 정렬한다. 작은 영역은 거부한다. 두 손가락 탐색으로 넘어가면 임시 드래그만 취소한다. 입력 취소와 마지막 손가락 해제에서 영역 확정을 중복 실행하지 않는다.
- overlay()는 임시 프레임과 확정 pdf_region을 현재 2D 카메라로 매번 투영해 Overlay의 SelectionBox(start_px, end_px, mode)에 전달한다. 좌우 방향과 무관하게 같은 캡처 스타일을 쓴다. 객체 박스 선택 로직을 호출하지 않는다. 기존 렌더러로 구분이 어려운 장식은 Compose에서 보완하되 프레임을 중복해서 그리지 않는다.
- hud()에 항상 `pdfRegion` 키를 넣는다. 확정 전과 이탈 후에는 null이다. 확정 후에는 아래 예시처럼 월드 mm 숫자 6개를 반환한다. pending은 기존 조건에 PdfArea의 첫 점·드래그·확정 영역 보유를 OR로 추가한다. 대기 중에도 뒤로 가기를 처리하도록 Android는 도구 ID를 함께 본다. 실시간 치수는 기존 HUD로 부족하면 별도 nullable `pdfDraftSize`에 widthMm, heightMm만 전달한다. 임시값으로 저장을 활성화하지 않는다.

```json
{"pdfRegion":{"minX":-60,"minY":-40,"maxX":60,"maxY":40,"widthMm":120,"heightMm":80},"pending":true}
```

### 출력 요청과 JNI v1.4

`Session::export_pdf_with_options(&mut self, options_json: &str) -> ApiResult<Vec<u8>>`에서 JSON을 파싱하고 Core 옵션으로 변환한다. 성공 시 기존 export_pdf처럼 self.warnings를 새 경고로 교체하고 바이트를 반환한다. 오류는 기존 lastError 경로로 전달한다.

| 키 | 형식과 허용값 | 처리 |
|---|---|---|
| scope | 문자열 all / region / selection | 필수. selection은 현재 세션의 선택 ID를 복사한다. |
| orientation | 문자열 auto / landscape / portrait | 필수 |
| showFrame | 불리언 | 필수 |
| colorMode | 문자열 color / monochrome | 필수. monochrome일 때만 true로 변환한다. |
| region | 객체 minX, minY, maxX, maxY | 선택. region 범위에서 명시값을 우선하며 생략 시 확정 pdf_region을 쓴다. 둘 다 없으면 오류다. |
| title | 문자열 | 선택. 생략 시 문서명이다. |

```json
{
  "scope": "region",
  "orientation": "landscape",
  "showFrame": false,
  "colorMode": "monochrome",
  "region": {"minX": -60, "minY": -40, "maxX": 60, "maxY": 40},
  "title": "브래킷 상세"
}
```

잘못된 JSON·자료형·열거값·명시 좌표를 거부한다. 유효하지 않은 명시값이 세션 값으로 대체되지 않게 한다. all과 selection에서는 region을 사용하지 않는다.

`jni_api.rs`의 METHODS에 `native_export_pdf_with_options(handle: jlong, options_json: JString) -> jbyte[]`를 등록한다. JString 변환 후 engine::export와 bytes 헬퍼를 재사용한다. Kotlin 서명은 `nativeExportPdfWithOptions(handle: Long, optionsJson: String): ByteArray?`, JVM 설명자는 `(JLjava/lang/String;)[B`다. 기존 native_export_pdf 포함 27개를 모두 유지해 총 **28개**다. 계약 v1.3을 v1.4로 올리고 registers_every_contract_method도 28로 변경한다. JNI_OnLoad의 JVM 버전 상수는 유지한다.

## 3. Android 연결 순서

기준 경로는 `android/app/src/main/java/com/dodocad/app/`이다.

1. NativeBridge.kt에 external 선언, bridge/CadNativeBridge.kt에 `exportPdfWithOptions(optionsJson: String): ByteArray?`를 추가한다. bridge/CadModels.kt에 CadTool.PdfArea("pdfArea"), Double 필드 6개의 PdfRegion, `HudState.pdfRegion: PdfRegion? = null`과 파서를 추가한다. 구 HUD의 누락 키·null을 허용한다.
2. viewmodel/AppSettings.kt에 아래 필드를 추가한다. 저장 키는 필드명과 같고 열거형은 JSON 문자열 ID를 쓴다. 기존 SharedPreferences 파일과 haptics 등 기존 키를 유지한다. 누락·잘못된 자료형·알 수 없는 ID는 해당 항목만 기본값으로 복구한다. 기존 한 번의 commit에 네 값을 포함한다.

| 필드 | 타입 | 기본 저장값 |
|---|---|---|
| pdfScope | PdfExportScope | all |
| pdfOrientation | PdfOrientation | auto |
| pdfShowFrame | Boolean | true |
| pdfColorMode | PdfColorMode | color |

3. ui/components/SettingsDialog.kt에서 Section.About 다음에 Section.Pdf를 추가한다. SectionTabs는 ‘PDF’, SectionList는 ‘PDF 내보내기’로 표시한다. PdfSection은 네 항목과 실시간 요약을 draft에서 읽는다. DraftSaver의 기존 인덱스를 유지한 채 뒤에 네 값을 추가하고 구 배열도 복구한다. 정보의 설정 초기화는 AppSettings() 초안으로 돌아가며 적용해야 저장한다. 저장 실패 시 초안을 유지한다.
4. ui/components/TopCadBar.kt와 TopBarActions에 ‘PDF로 내보내기’와 ‘선택 영역 PDF 내보내기’를 연결한다. MainActivity.kt의 rememberFileActions에서 일반 PDF만 적용된 pdfScope로 분기한다. all 또는 유효한 selection은 즉시 기존 PDF launcher를 호출한다. 빈 선택은 스낵바로 끝낸다. region과 전용 메뉴는 PdfArea로 진입한다. 다른 ExportKind는 그대로 둔다.
5. MainActivity.kt에서 캔버스 위에 [상태별 플로팅 바](../design/PDF_REGION_AND_SETTINGS_SPEC.md)를 배치한다. 48dp 이상, 좁은 폭은 치수와 동작 두 줄, 큰 글씨는 FlowRow를 사용한다. 취소·BackHandler·Esc는 직전 도구와 모드를 복원한다. 다시 지정은 PdfArea를 재설정한다.
6. viewmodel/CadViewModel.kt에서 SAF 호출 직전 범위·옵션·명시 영역·문서 식별자와 revision을 보관한다. 선택 출력은 콜백까지 선택을 유지하고 변경 여부를 검사한다. 중복 실행을 막는다. `CreateDocument("application/pdf")`와 suggestedName(ExportKind.Pdf)을 재사용한다. URI가 null이면 대기 요청만 해제하고 캡처를 유지한다. 복귀 시 문서나 선택이 달라졌거나 요청이 유실됐다면 출력을 중단한다.
7. save의 PDF 분기에서 commands 실행 문맥으로 exportPdfWithOptions를 호출한다. null·빈 바이트는 쓰지 않는다. 스트림 쓰기와 close가 성공해야 경고를 전달하고 2D Select로 복귀한다. 실패하면 재시도할 수 있게 영역을 유지한다. PDF 출력으로 원본 title·savedRevision을 갱신하지 않는다.
8. `res/values/strings.xml`에 명세의 메뉴·탭·설정·힌트·오류·취소·저장·다시 지정 문구와 접근성 설명을 한국어로 둔다. 치수는 위치 지정 인수가 있는 ‘선택 영역 %1$s × %2$s mm’로 제공한다.

## 4. 완료 기준과 회귀 방지

- **Core 단위·렌더 검사** — 같은 글꼴 환경에서 기존 두 API와 기본 옵션의 결과·경고를 비교한다. 가로·세로·정사각형, 강제 방향, 도면틀 유무, 1:1 양쪽 축척을 검증한다. 120 × 80 mm 영역을 가로·무틀로 출력하면 area는 277 × 190 mm, s는 120/277이다. 좌우를 채우고 위아래에는 같은 여백이 남아야 한다. 경계를 가로지르는 선·치수·한글을 넣고 실제 PDF를 렌더해 클립 바깥 잉크와 표제란 손상을 확인한다. 흑백은 모든 Pen의 INK와 한글 Form 출력을 함께 검사한다.
- **세션 단위** — Tool 24개 왕복, 3D 진입, 역방향 드래그, 두 점, 핀치 중단, 재투영, 다시 지정, pending, 문서 교체를 검증한다. 빈 선택·숨김·삭제 ID, 미지정·역전·비유한 좌표, 1e-6 이하, 잘못된 JSON은 오류여야 한다.
- **AppSettingsTest** — 구 저장소, 일부 손상, 네 필드 왕복, 기존 값 유지, 초기화와 적용·취소를 확인한다. Compose 테스트로 회전 후 초안·요약 유지, 320dp 폰과 600dp 이상 레일의 48dp 대상 및 큰 글씨 배치를 확인한다.
- **NativeBridgeTest 및 기기 계측** — JNI 28개 등록과 기존 PDF 호출을 확인한다. 새 메서드로 영역·선택·흑백·한글 문서를 내보내 PDF 헤더, 페이지 방향, 클립, Form XObject, 경고와 실패 반환을 검사한다. 실제 SAF에서 취소·쓰기 실패·성공, 직전 도구 복귀와 성공 후 Select를 구분한다.
- **보존 범위** — gpu.rs, scene_3d.wgsl, compileSdk 37.1, minSdk 26, AndroidManifest.xml과 기존 권한, 태블릿 3열 작업 화면을 유지한다. v0.5.2 한글 PDF·DWG 및 DXF 수정과 관련 테스트를 유지하고 새 경고가 없어야 한다. 완료 보고에서 Rust, Kotlin, 기기 계측, 실제 PDF 렌더 결과와 미검증 항목을 분리한다.
