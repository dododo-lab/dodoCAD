# Claude Code 개발 요청 · dodoCAD v0.7.0

[정밀 표시 규격](../design/PRECISION_POLISH_SPEC_V7.md) · [웹 시안](../../design_preview/index.html) · [v0.6.0 출력 동작](../design/PDF_REGION_AND_SETTINGS_SPEC.md)

이번 인계의 목표는 밀집 도면에서 가까운 교차점을 보존하고 반복 계산과 할당을 줄이면서, 출력 범위와 이번 출력 옵션을 도면에서 바로 확인하도록 하는 것이다. 아래는 구현 요청과 완료 기준이다. 웹 시안은 모의 저장창까지 제공한다.

## 변경 경계

- JNI 계약 **v1.4, 28개 메서드**의 이름·인자·반환형·등록 순서를 유지한다. 기존 JSON 필드와 의미, 오류 응답도 유지한다. HUD에 선택적 필드 두 개만 추가한다.
- `gpu.rs`, `scene_3d.wgsl`, `window.rs`, `AndroidManifest.xml`은 변경하지 않는다. `compileSdk 37.1`, `minSdk 26`, 태블릿의 좌측 도구·중앙 캔버스·우측 인스펙터 3열을 보존한다.
- v0.5.2 한글 벡터 PDF 및 DWG 무경고 수정, v0.6.0 선택 영역 PDF와 설정을 회귀 기준으로 삼는다. 실제 오류나 유효한 경고를 일괄 억제하지 않는다.

## 1. Rust 코어 · `crates/dodo-core/src`

| 파일 | 구현 계약 |
|---|---|
| `document.rs` | 기존 레이어 벡터의 순서를 유지하고 파생 인덱스 `layer_index: HashMap<LayerId, usize>`를 둔다. 기본 생성·로드·가져오기·복원 시 재구축하고 추가 시 새 위치를 기록한다. 삭제 시 삭제 키를 지우고 뒤로 밀린 위치를 모두 갱신한다. 레이어 변경 명령과 실행 취소·다시 실행 경로도 같은 갱신 함수를 거친다. 인덱스는 저장하지 않는다. `layer(id)`는 맵과 벡터의 get을 사용하고 `is_visible(e)`, `is_editable(e)`도 이를 통해 평균 O(1)로 조회한다. 없는 ID와 잠금·숨김 처리 결과를 유지한다. |
| `snap.rs` | Intersection의 반경 후보 `pieces`를 커서에서 **유한 선분 또는 원호 위 최근점**까지의 거리 오름차순으로 정렬한 뒤 상위 256개만 남긴다. 끝점도 비교하고 거리가 같으면 ID와 원래 조각 순서로 결정한다. 같은 객체 쌍을 제외하고 `a.bbox().intersects(b.bbox())`가 참인 쌍만 정밀 교차 계산한다. 기존 반경 검사와 최종 스냅 우선순위는 유지한다. |
| `pdf_io/glyphs.rs` | `system_font_blobs()`의 정적 저장소를 `OnceLock<Vec<(Vec<u8>, Vec<u32>)>>`로 변경하고 읽기 전용 슬라이스를 반환한다. 파일을 처음 읽을 때만 `preferred_indices(&bytes)`를 호출한다. 글꼴 바이트와 .ttc의 한국어 우선 페이스 목록을 함께 재사용하고 단일 글꼴과 대체 글꼴 순서도 유지한다. |
| `pdf_io.rs` | `PdfScope::Region(region)`은 기존 유효성 검사 뒤 `doc.query(region)`으로 R*-Tree 후보를 얻는다. 현재 query가 보장하는 ID 오름차순을 보존하고 표시 레이어만 펜으로 변환한다. 경계를 가로지르는 객체와 페이지 클리핑을 유지한다. 전체·객체 선택 경로는 그대로 둔다. 출력 객체 수에 비례해 `Content.text` 용량을 미리 예약한다. 크기 계산은 오버플로와 과도한 초기 할당을 제한한다. |

**코어 검증**

- 5,000개 이상 엔티티로 고정 도면을 만들고 여러 위치·반경에서 query 결과와 전수 검사 ID 목록을 비교한다. snap 적중·미적중, 숨김·잠금, 경계 접촉을 확인한다. 같은 장비와 빌드에서 준비 실행 후 query와 snap의 반복 시간 중앙값·95백분위를 변경 전후로 기록한다. 시간만으로 정밀도를 판정하지 않는다.
- 반경 내 앞쪽 ID 256개 이상에 먼 조각을 넣고 뒤쪽 ID 두 선이 커서 근처에서 교차하도록 만든다. 입력 순서를 바꿔도 같은 최근접 교차점이 반환되어야 한다. 선분·원호, 경계 접점, 동률도 포함한다.
- 생성 → 중간 레이어 삭제 → 추가 → 실행 취소·다시 실행 → 저장·로드·복원 단계마다 맵과 벡터 길이, 각 ID의 위치, 삭제 ID의 부재, 가시성·편집 가능 여부를 대조한다. PDF는 숨김 제외, 출력 순서, 한글 벡터, 재출력 시 글꼴 순서를 확인한다.

## 2. Rust 렌더러 · `crates/dodo-render`

- `src/draw_list.rs`에서 중복점 제거 후 `p.len() == 2 && !closed`인 실선은 법선 하나로 처리한다. 영길이 제외, 화면 클리핑, 선폭·끝 모양을 유지한다. 점선은 기존 위상과 연결을 보존한다. `scratch_pts`, `scratch_normals`, `scratch_tris`는 비우고 용량을 재사용한다. 중첩 호출과 조기 반환 후에도 버퍼를 회수한다.
- `src/scene2d.rs`에서 장면당 한 번 `selection`으로 `HashSet<EntityId>`를 만들어 평균 O(1)로 포함 여부만 확인한다. 그리기 순서는 기존 순서를 따른다. Builder의 `points_buf`, `dash_buf`를 형상마다 재사용한다.
- 화면으로 투영한 경계의 긴 변이 **0.35px 미만**인 비선택·비주석·비작도보조 형상만 LOD로 생략한다. 0.35px 이상, 선택 객체, 문자·치수, 작도 보조선과 오버레이는 유지한다. 회전·크기·여백을 고려한 문자 경계가 화면과 완전히 분리될 때만 아틀라스 레이아웃을 건너뛴다. 화면 경계가 불확실하면 그린다. 출력·스냅·선택 데이터에는 적용하지 않는다.

```rust
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PdfCaptureOverlay {
    pub min_px: Vec2,
    pub max_px: Vec2,
    pub confirmed: bool,
}
// 기존 Overlay에 다음 필드를 추가한다.
// pub pdf_capture: Option<PdfCaptureOverlay>,
```

브리지에서 참조할 수 있게 타입을 공개하고 기본값은 None으로 둔다. `SelectionBox`와 분리해 2D 도면 위에 그린다. 첫 점은 같은 두 좌표와 false일 때 표식 하나만 그린다. 규격서의 겹치지 않는 외부 네 면 `#05090D @ 42%` → 내부 `#50E4CF @ 8%` → 민트 2dp 점선(7/4dp, 드래그 78%, 확정 100%) → 4코너 8dp 민트 핸들 순이다. 확정 시 중앙 4dp에 `#092126`을 넣는다. 기존 `linear`와 `dp()`를 사용하고 화면 좌표에 밀도를 중복 적용하지 않는다.

**렌더 검증** — `tests/headless.rs`의 기존 픽셀 테스트를 기준 변경 없이 100% 통과시킨다. PdfCaptureOverlay 유무, 첫 점, 드래그·확정, 역방향 입력, 화면 밖 모서리, 서로 다른 밀도를 추가한다. 바깥 네 면과 모서리의 동일한 딤, 내부 틴트, 선과 공백, 네 코어를 선형 합성 기준으로 비교한다. 두 점 실선·점선과 LOD 경계, 일부만 보이는 문자도 대조한다.

## 3. Android 브리지 · `crates/dodo-android-bridge/src`

1. `session.rs`의 `layers_revision: u64`는 레이어 목록·순서·이름·색·표시·잠금·activeId가 바뀔 때 갱신한다. 문서 교체, 가져오기, 복원, 실행 취소·다시 실행을 포함한다. 커서 이동과 확대만으로는 올리지 않는다.
2. `engine.rs`에 `published_hud_rev`와 `published_layers_rev`를 별도로 둔다. 최초 1회 모두 게시하고 이후 해당 리비전이 다를 때만 값 생성과 JSON 직렬화를 수행한다. 성공적으로 게시한 뒤에만 번호를 기록한다. 세션 교체 시 두 캐시를 무효화한다. HUD 경고·햅틱·단계 변화가 누락되지 않게 한다.
3. `Tool::PdfArea`의 기존 `selection_box: self.selection_box.or_else(|| self.pdf_frame())` 결합을 해제한다. `pdf_frame()`은 도면의 확정 영역 또는 드래그 양 끝을 화면에 재투영하고 Y축 반전을 고려해 축별 min/max를 반환한다. 확정 영역만 true다. 첫 점은 한 점으로 보내고 대기·종료 시 None을 보낸다. 기존 `pdfRegion`, `pdfDraftSize`와 입력 복구 동작을 유지한다.
4. `hud()`의 기존 데이터 객체에 아래 필드를 추가한다. 기존 `snap.kind`, `selection`, `cursor`는 유지한다.

| 필드 | 값 | 구버전 또는 잘못된 값 |
|---|---|---|
| `zoomPxPerMm` | 2D 카메라 `px_per_mm`, 유한한 양수 | 0.0, 표시 생략 |
| `entityCount` | 문서 전체 엔티티 수, 숨김 포함 | 0 |

같은 리비전으로 연속 게시할 때 추가 직렬화 0회, 커서 이동 시 레이어 직렬화 0회, 레이어 수정 시 새 목록 게시를 계측한다. 새 문서가 같은 번호로 시작하는 경우도 검사한다.

## 4. Android와 README

- `CadModels.kt`에 `HudState.zoomPxPerMm: Double = 0.0`, `entityCount: Int = 0`을 추가한다. 각각 누락·null·잘못된 타입·음수·비유한 값과 개수의 소수·Int 범위 초과를 안전하게 처리한다. 확장 필드 하나 때문에 HUD 전체를 버리지 않는다.
- `CadViewModel.kt`의 `refresh()`에는 이미 `layersJson == layersText` 비교가 있다. 동일 문자열은 재파싱하지 않고 기존 목록을 유지한다. 현재 HUD 동일 시 조기 반환하므로 레이어만 변경되는 경우를 테스트한다. 두 문자열을 독립 비교하고 양쪽이 같을 때만 전체 처리를 건너뛴다. 브리지 교체 시 캐시를 비운다.
- `startPdfArea()` 진입 성공 시 AppSettings에서 방향·도면틀·색상만 복사해 ViewModel의 임시 상태로 둔다. `MainActivity.kt`는 이 값과 변경 콜백을 바에 연결한다. `preparePdf(Region)`에서 임시값을 덮어쓴 설정 사본으로 `PdfExportRequest.of`를 만들고 SAF 호출 전에 고정한다. 다른 범위는 저장된 설정을 쓴다. 설정 저장 함수는 호출하지 않는다. 다시 지정·화면 회전·SAF 취소·실패 시 유지하고 성공·캡처 취소·문서 교체 시 폐기한다.
- `PdfCaptureBar.kt`는 `hud.pdfRegion != null`일 때만 ‘A4 자동 → 가로 → 세로 → A4 자동’, ‘도면틀 ↔ 무틀’, ‘컬러 ↔ 흑백’을 표시한다. 48dp 이상, FlowRow, 한 줄 문구, 2dp 시안 초점, 규격서의 contentDescription과 stateDescription을 적용한다. busy일 때 입력을 잠근다.
- `PrecisionHud.kt`는 기존 guide·measure·좌표·onInput을 유지한다. 규격서의 9종 한국어 스냅, `selection.size > 0`일 때 선택 수, 유효 배율을 표시한다. 좁으면 상태 줄을 분리한다. 자동 낭독은 단계·선택 수 변화로 제한한다.
- `CadViewportSurface.kt`의 `isFinger()`에서 `listOf(...)`를 직접 비교 또는 when으로 바꾼다. 기존 손가락·펜·마우스 판정과 포인터 인덱스 처리를 유지한다. 모든 새 문구와 접근성 설명은 `strings.xml`에서 관리한다.
- `README.md`에 v0.6.0 선택 영역과 기본 설정, v0.7.0 이번 출력 옵션·정밀 HUD·코어/렌더러/브리지 최적화를 구분한다. JNI v1.4 28개 메서드 유지와 실제 측정 환경·결과를 기록한다.

## 완료 확인 및 회신

- [ ] `cargo test -p dodo-core`, `cargo test -p dodo-render`, `cargo test -p dodo-render --test headless`, `cargo test -p dodo-android-bridge` 결과와 기존·추가 테스트 수, 성능 전후 수치를 첨부한다. GPU 미지원으로 건너뛴 검사는 별도 표기한다.
- [ ] Android 디렉터리에서 `./gradlew :app:testDebugUnitTest :app:assembleDebug`를 실행한다. PdfExportTest는 비기본 설정 진입, 순환·재시도·취소·저장, 다른 범위와 영구값 불변을 검사한다. CadJsonTest는 기존 및 확장 JSON, 잘못된 값, 선택 수와 전체 수 구별을 검사한다.
- [ ] JNI 선언과 네이티브 등록을 대조해 28개 서명이 동일한지 확인한다. 보존 파일의 변경 여부도 보고한다.
- [ ] 320·360·412dp 및 3열 태블릿에서 글자 확대, 키보드 초점, TalkBack, HUD 탭, 두 모서리 탭·드래그·핀치, 저장창 취소와 실제 파일 재열기를 확인한다. 한글 벡터 PDF와 기존 DWG 회귀 샘플을 포함한다. 자동 테스트·설치·실기기 확인 결과를 구분하고 미검증 항목을 남긴다.
