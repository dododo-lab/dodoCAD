# dodoCAD

Android용 모바일 CAD 앱입니다. mm 단위 2D 정밀 제도가 기본이고, 닫힌 단면을 3D로 돌출해 확인하고 STL로 내보냅니다. 기하 커널과 렌더러는 Rust, 화면은 Jetpack Compose입니다.

| 2D 제도 | 3D 돌출 |
|---|---|
| ![2D](docs/renders/preview_2d.png) | ![3D](docs/renders/preview_3d.png) |

위 이미지는 이 저장소의 렌더러가 Metal에서 헤드리스로 그린 실제 출력입니다.

## 현재 상태

| 항목 | 상태 |
|---|---|
| Rust 커널·렌더러·브리지 | ✅ macOS에서 `cargo test --workspace` **301 / 301 통과** (v0.10.0, 외부 DWG 표본 폴더가 필요한 1개는 제외, `-D warnings`와 `cargo clippy --all-targets` 경고 0건, `cargo fmt --check` 통과) |
| Android 네이티브 라이브러리 (`.so`) | ✅ `scripts/build-android-rust.sh`로 `arm64-v8a` / `x86_64` ELF 빌드 완료 (오류·경고 0건) |
| Debug APK (`:app:assembleDebug`) | ✅ `android/app/build/outputs/apk/debug/app-debug.apk` 빌드 성공 (`compileSdk 37.1`) |
| 단위 테스트 (`:app:testDebugUnitTest`) | ✅ **121 / 121 통과** (v0.10.0) |
| Lint (`:app:lintDebug`) | ✅ **오류 0건, 경고 0건** (`No issues found.`) |
| 계측 테스트 (`:app:connectedDebugAndroidTest`) | ✅ **7 / 7 통과** (v0.10.0, `dodocad_tablet_arm64` API 37.0, JNI 29개 등록 · V10 신규 액션 7종 왕복 · 자동 저장 복구 포함) |
| 에뮬레이터 실실행 (폰 · 태블릿 · DWG 외부 열기 · 설정) | ✅ v0.10.0 태블릿 2D 레이어 개수·선종·편집 버튼 및 3D 솔리드 치수·체적 카드·시점 칩(`dodocad_tablet_arm64` Vulkan `1760×1440`, 오류 0건) 확인; v0.9.0 모따기 안내(`dodocad_arm64`) 확인 |
| PDF 벡터 인쇄 출력 & 로고 시각 검증 | ✅ macOS Quartz 렌더링 확인 (`docs/renders/bracket_01_pdf_page.png`, `docs/renders/dodocad_logo_preview.png`) |
| 실기기 전용 항목 (물리 S-Pen 배럴/필압 · 실제 트랙패드 · DeX · 폴더블 · 60fps 측정 · 구형 GLES 실기기) | **미검증** (에뮬레이터만 확인) |

### v0.10 추가 기능
앱의 `versionName`은 아직 올리지 않았습니다. v0.10은 이번 변경의 구분명입니다.

- **결합(`J`)**: 끝점이 0.0001mm 안에서 맞닿은 열린 선·호·폴리선을 가장 적은 수의 폴리선으로 잇습니다. 갈라지는 곳이 있으면 경로를 나누고, 고리는 닫힌 폴리선이 됩니다. 레이어와 보조선 여부는 이어진 객체 중 ID가 가장 작은 것을 따릅니다([topology.rs](crates/dodo-core/src/edit/topology.rs)).
- **분해(`X`)**: 사각형과 폴리선을 구간마다 선과 호로 나눕니다. 결합과 분해는 결과를 새로 선택하고, 실행 취소와 다시 실행은 선택까지 되돌립니다.
- **원호·폴리선 속성**: 호의 반지름·시작각·회전각을 중심을 고정한 채 고칩니다. 음수 회전각은 시계 방향으로 그린 뒤 반시계 기준으로 표시합니다. 폴리선은 `닫힌 윤곽` 스위치로 여닫으며, 열어도 닫는 구간의 호를 기억합니다.
- **레이어 편집**: 이름·색·선종·돌출 포함을 한 번에 바꿉니다. 목록에는 객체 수와 선종을 함께 보입니다([LayerSheet.kt](android/app/src/main/java/com/dodocad/app/ui/components/LayerSheet.kt)).
- **격자 표시**: 상단 스냅 메뉴와 앱 설정에서 2D·3D 격자를 함께 켜고 끕니다. 간격과 그리드 스냅(`G`)은 그대로입니다.
- **3D 시점과 요약**: `등각 / 평면 / 정면 / 측면` 칩과, 가로·세로·높이·체적·삼각형 수를 보이는 카드를 더했습니다. 맞춤은 보던 방향을 유지합니다. 평면·정면·측면은 오빗 한계(5°~85°) 안의 근사 시점입니다([SolidHud.kt](android/app/src/main/java/com/dodocad/app/ui/components/SolidHud.kt)).
- **게시 비용**: 레이어 목록은 문서나 이력 위치가 바뀔 때만 다시 세고 게시합니다. 이동·확대·선택 1,000회에는 0회입니다. 체적과 치수는 모델을 만들 때 한 번만 잽니다.
- **JNI 계약 v1.5 유지 (총 29개)**: 새 명령 7종은 모두 `nativeExecuteAction`으로 보냅니다.

### v0.9 안정화

- **한 외곽선의 모따기**: 모따기(`K`)도 모깎기처럼 사각형이나 폴리선의 이웃한 두 직선 변을 받습니다. 선택 순서와 관계없고, 곡선을 짚으면 옆의 직선으로 대신하지 않습니다. 0mm는 형상을 바꾸지 않습니다([edit.rs](crates/dodo-core/src/edit.rs)).
- **모서리 미리보기**: 모깎기와 모따기는 첫 변을 민트 표식으로 남기고, 조준한 변과 이어질 호나 선을 확정 전에 보여 줍니다. 실행과 같은 계산을 씁니다.
- **첫 선택 유지**: 둘째 입력이 빗나가거나 수치가 너무 커도 첫 변과 수치를 잃지 않습니다. 안내에 현재 거리나 반지름을 함께 적습니다.
- **대화상자 보호**: 설정, 파기 확인, 배열 복사, 문자 입력, 경고 상세가 열려 있으면 모든 도면 단축키를 막습니다. 고정 도크에서도 적용하지 않은 치수가 있으면 `Esc`와 뒤로 가기가 먼저 묻습니다.
- **자동 저장**: 내보낸 내용과 리비전·제목·저장 여부가 같은 시점을 가리킵니다([AutosaveWriter.kt](android/app/src/main/java/com/dodocad/app/viewmodel/AutosaveWriter.kt)). 128MiB를 넘는 복구 사본은 읽지 않고 보호하며, 손상된 사본은 남은 `.bak`·`.new`까지 함께 보관합니다.
- **초안 복원**: 저장된 설정·배열 초안이 손상됐거나 이전 형식이면 읽을 수 없는 항목만 기본값으로 바꿉니다.
- **돌출 재계산**: 도면 전체의 돌출은 문서가 바뀔 때만 계산하고 실패도 기억합니다. 전체가 단면이 아닌 도면에서 선택을 100번 바꿔도 전체 돌출은 처음 한 번뿐입니다. 이때 257개 이상 고르면 2D 채움만 생략하고, 3D와 STL은 모두 시도합니다.
- **메모리**: 메시를 GPU에 올릴 때의 중간 `f32` 배열을 없앴습니다. 수밀 검사와 윤곽 연결은 필요한 크기를 미리 잡습니다.
- **JNI 계약 v1.5 유지 (총 29개)**: 메서드 추가·변경 없음.

### v0.8 추가 기능
- **연장(`E`)**: 열린 선·호·폴리선의 가까운 끝을 처음 만나는 보이는 경계까지 늘입니다. 호는 같은 원을 따르고, 잠긴 레이어의 형상도 경계로는 씁니다. 누르거나 가리키면 결과를 점선으로 미리 봅니다.
- **모따기(`K`)**: 두 직선을 교점에서 같은 거리만큼 물려 잇습니다. 기본 5mm이고 0mm면 교점에서 결합합니다. 실패해도 첫 선택을 유지합니다.
- **속성 인스펙터**: 선택한 객체의 경계, 레이어, 보조선, 종류별 치수를 보여 줍니다. 하나면 선·원·사각형·문자의 치수를 고치고, 여러 개면 레이어와 보조선을 한 번에 바꿉니다. 태블릿은 `레이어 | 속성 | 키패드` 탭, 휴대전화는 하단 시트입니다([PropertiesSheet.kt](android/app/src/main/java/com/dodocad/app/ui/components/PropertiesSheet.kt)).
- **배열 복사**: 행·열 또는 원 위에 선택을 복사합니다. 한 번에 추가하는 사본은 500개까지이고 실행 취소 한 번으로 모두 지웁니다([ArrayDialog.kt](android/app/src/main/java/com/dodocad/app/ui/components/ArrayDialog.kt)).
- **전체 선택(`Ctrl/Meta+A`)**: 보이고 잠기지 않은 객체를 모두 고릅니다. 이력에는 남지 않습니다.
- **이력 상한**: 실행 취소는 최근 200건까지입니다. 넘치면 가장 오래된 것부터 버립니다.
- **자동 저장 복구**: 손상된 복구 파일은 지우지 않고 따로 보관합니다([오류 복구](#오류-복구)).
- **보조선 제외 통일**: 선택한 형상만 돌출할 때도 보조선을 단면에서 뺍니다. v0.7까지는 직접 고른 보조선이 단면에 들어갔습니다.
- **JNI 계약 v1.5 (총 29개)**: `nativeExecuteAction(handle: Long, actionJson: String): String` 추가. 나머지 28개는 그대로입니다. 도구는 26개이고 HUD에 `selectionSummary`를 더했습니다.

### v0.7 추가 기능
- **이번 출력 옵션**: PDF 영역을 확정하면 캡처 막대의 칩으로 용지 방향(`A4 자동 → 가로 → 세로`), 도면틀, 색상을 바로 바꿉니다. 앱 설정에서 시작하지만 저장된 설정은 바꾸지 않습니다([PdfCaptureBar.kt](android/app/src/main/java/com/dodocad/app/ui/components/PdfCaptureBar.kt)).
- **영역 오버레이**: 바깥 딤, 안쪽 틴트, 민트 점선, 모서리 표식을 객체 선택 상자와 분리해 그립니다(`PdfCaptureOverlay`).
- **정밀 HUD**: 좌표에 활성 스냅 이름, 선택한 객체 수, 배율(`px/mm`)을 더했습니다. 좁은 화면에서는 상태를 둘째 줄로 내립니다. 화면 읽기는 단계와 선택 수가 바뀔 때만 자동으로 알립니다.
- **코어**: 레이어를 ID 맵으로 찾습니다. 교차점 후보는 ID 순서가 아니라 커서와의 거리로 256개를 고르므로 밀집 도면에서도 가까운 교차점을 놓치지 않습니다. 영역 PDF는 R\*-Tree로 객체를 찾고, 시스템 글꼴의 페이스 순서를 재사용합니다.
- **렌더러**: 두 점 실선 전용 경로, 작업 버퍼 재사용, 선택 집합 조회. 화면에서 0.35px보다 작은 형상과 완전히 벗어난 문자는 그리지 않습니다. 선택·치수·작도 보조선은 항상 그립니다.
- **브리지**: HUD와 레이어를 리비전이 바뀔 때만 따로 직렬화합니다. 레이어 응답의 `revision`은 그 목록을 게시한 시점의 값입니다.
- **JNI 계약 v1.4 유지 (총 28개)**: 메서드 추가·변경 없음. HUD에 선택적 필드 `zoomPxPerMm`, `entityCount`만 더했습니다.

밀집 도면(객체 8,600개, 레이어 68개)에서 v0.6.0과 비교한 시간입니다. Apple M1 Max, macOS, Rust 1.99.1 release 빌드에서 번갈아 세 번 실행한 중앙값과 95백분위의 가운데 값이며, Android 기기에서는 재지 않았습니다.

| 연산 | v0.6.0 중앙값 / p95 | v0.7.0 중앙값 / p95 |
|---|---|---|
| 공간 쿼리 (반경 10mm) | 4.2 / 6.2 µs | 4.2 / 6.2 µs |
| 스냅 (일반 배율) | 2.2 / 3.0 µs | 2.2 / 3.1 µs |
| 스냅 (축소해 조각이 많을 때) | 215 / 270 µs | 84 / 119 µs |
| 스냅 (한 점 둘레에 조각 600개) | 1,896 / 2,102 µs | 1,256 / 1,540 µs |
| 전체 객체의 표시 여부 조회 | 141 / 174 µs | 92 / 101 µs |
| 영역 PDF 출력 | 627 / 741 µs | 199 / 251 µs |
| 한글 한 줄 PDF 출력 | 282 / 387 µs | 285 / 373 µs |

### v0.6 추가 기능
- **선택 영역 PDF**: 드래그하거나 두 모서리를 탭해 도면의 일부만 A4에 맞춰 내보냅니다. 영역 밖은 벡터 클리핑으로 자릅니다.
- **PDF 설정**: 기본 출력 범위(전체·영역·선택한 객체), 용지 방향, 도면틀, 컬러·흑백을 앱 설정에 저장합니다.
- **JNI 계약 v1.4 (총 28개)**: `nativeExportPdfWithOptions` 추가. 나머지 27개는 그대로입니다.

### v0.5 추가 기능
- **DWG 가져오기**: R12~R2018+ 도면을 읽기 전용으로 엽니다([dwg_io.rs](crates/dodo-core/src/dwg_io.rs)). 해독은 순수 Rust 크레이트 `acadrust`가 맡고, 옮기지 못한 객체는 종류와 개수를 알립니다.
- **앱 설정**: 파일 메뉴 또는 `Ctrl+,`. 새 도면 기본값, 입력, 자동 저장, Android 기본 앱 연결([SettingsDialog.kt](android/app/src/main/java/com/dodocad/app/ui/components/SettingsDialog.kt))
- **다른 앱에서 열기**: 파일 관리자의 `.dwg` · `.dxf` · `.dodo.json`을 받습니다. 형식은 확장자가 아니라 내용으로 정합니다.
- **JNI 계약 v1.3 (총 27개)**: `nativeImportDwg(handle: Long, data: ByteArray): String` 추가. 나머지 26개는 그대로입니다.

### v0.4 추가 기능
- **PDF 내보내기**: 파일 메뉴 `PDF 내보내기`. 표시 중인 2D 도면을 A4 한 장의 벡터 PDF 1.4로 저장합니다([pdf_io.rs](crates/dodo-core/src/pdf_io.rs)). 용지 방향과 축척을 자동으로 정하고 도면틀·표제란·백지용 색·선종·치수를 넣습니다. [샘플](docs/renders/Bracket_01.pdf)
- **브랜드 아이콘**: `Do+CAD` 마크의 adaptive icon(원형·테마 단색 포함)과 Android 12+ 시스템 시작 화면
- **실행 모션**: 콜드 런치에서 프로세스마다 한 번 재생하는 1.1초 모션([LaunchSplashOverlay.kt](android/app/src/main/java/com/dodocad/app/ui/components/LaunchSplashOverlay.kt)). 탭·Esc·뒤로 가기로 건너뛰며 애니메이션 배율 0이면 생략합니다.
- **JNI 계약 v1.2 (총 26개)**: `nativeExportPdf(handle: Long): ByteArray?` 추가. 나머지 25개는 그대로입니다.

| `Do+CAD` 브랜드 로고 | 벡터 PDF A4 인쇄 출력 | 실행 스플래시 (에뮬레이터) | `PDF 내보내기` 메뉴 |
|---|---|---|---|
| ![Do+CAD Logo](docs/renders/dodocad_logo_preview.png) | ![PDF Output](docs/renders/bracket_01_pdf_page.png) | ![Android Splash](docs/renders/android_v04_splash.png) | ![PDF Menu](docs/renders/android_v04_menu_pdf.png) |

### v0.3 태블릿 네이티브 추가 기능
- **멀티윈도우/DeX/리사이즈 지원**: `AndroidManifest.xml` `<supports-screens>`, `faketouch`, `resizeableActivity="true"`, `configChanges` 적용 → 회전·분할 화면·창 크기 변경·키보드 도킹 시 Activity 재생성 및 `SurfaceView` 깜박임 방지
- **Expanded 태블릿 3열 워크스페이스 (`≥ 840×520dp`)**: 좌측 세로 도구 레일(`80dp`, `TabletToolRail.kt`) + 중앙 가변 뷰포트(`barsOutside` 기반 정확한 `Fit`) + 우측 비-오버레이 도킹 인스펙터(`320dp`, `레이어 | 키패드` 탭 + 접기/펼치기) + 3D 하단 중앙 플로팅 높이 슬라이더 바
- **Medium 태블릿 / 폴더블 (`600~839dp`)**: 상단 Undo/Redo + 원탭 **`펜 전용(S-Pen)`** 토글 + 인스펙터 토글, 하단 중앙 정렬 툴바
- **태블릿 주변기기 네이티브 입력**: 마우스/트랙패드 휠 스크롤 줌(`onGenericMotionEvent` `ACTION_SCROLL`, Android 14+ 두 손가락 트랙패드), 우클릭/중클릭/S-Pen 배럴 버튼 2D 팬·3D 오빗(`TouchEvent` 하위 호환 `scrollY`/`buttonState`), 마우스·스타일러스 십자 커서(`PointerIcon.TYPE_CROSSHAIR`), 하드웨어 키보드 단축키(`CadKeyboardShortcuts.kt`: `Ctrl/Meta+Z`, `Ctrl/Meta+Shift+Z`/`Ctrl+Y`, `Esc`, `Del`/`Backspace`, `F`, `2`/`3`, `L/P/C/A/R/T/M/S/G` — 키패드·문자창 입력 중 자동 차단)
- **버그 수정**: 펜 전용 모드가 마우스 입력까지 차단하던 문제 해결

| Pixel Tablet 가로 2D (3열 도킹) | Pixel Tablet 가로 3D (`키패드` 도킹) | 도크 접힘 전체 폭 2D | 태블릿 세로 (Medium) |
|---|---|---|---|
| ![Tablet 2D](docs/renders/android_tablet_2d.png) | ![Tablet 3D](docs/renders/android_tablet_3d.png) | ![Tablet 2D Wide](docs/renders/android_tablet_2d_wide.png) | ![Tablet Portrait](docs/renders/android_tablet_portrait.png) |

### v0.2 추가 기능
- **작도/편집 도구 UI 연결**: Draw 탭 `문자(Text)` (다중행·높이·회전 다이얼로그), Edit 탭 `배율(Scale)`·`대칭(Mirror)` (기준점/축 고스트 미리보기, 치수 입력)
- **레이어 관리 & 그리드 간격**: 레이어 추가(이름 + 8색 팔레트) / 삭제(마지막 1개 보호, 소속 엔티티 이동, Undo/Redo 복원), 스냅 팝오버 그리드 간격 칩(`1 / 5 / 10 / 25 / 50 mm`, 2D/3D 그리드 동기화)
- **DXF 호환성 확장**: `INSERT`(블록 참조 전개, 아핀 변환, 행·열 배열, 중첩 깊이 ≤ 8, 순환 참조 방지), `MTEXT`(포맷 코드 정리 후 다중행 `Text`), `ELLIPSE`(적응형 `Polyline`, 닫힌 타원 3D 돌출 지원), `SPLINE`(Cox–de Boor 평가 → `Polyline`), `HATCH`(경계 윤곽 추출, `dxf 0.6.2` 전처리 우회)
- **JNI 계약 v1.1 (총 25개)**: `nativeSubmitText`, `nativeAddLayer`, `nativeDeleteLayer`, `nativeSetGridStep` 추가, HUD `gridStepMm`·`textPrompt` 확장
- **경고 0건 및 UI 버그 수정**: `window.rs` 비-Android 경고 2건 제거, Lint 경고 2건(`UnusedAttribute`, `ModifierParameter`) 수정, `MainActivity.kt` `Panel()` 헤더 텍스트 대비(`onSurface`) 수정

| v0.2 Draw 탭(`문자`) | v0.2 Edit 탭(`배율`·`대칭`) | 레이어 관리 | 레이어 추가 | 스냅·그리드 칩 |
|---|---|---|---|---|
| ![v0.2 Draw](docs/renders/android_emulator_v02_draw.png) | ![v0.2 Edit](docs/renders/android_emulator_v02_edit.png) | ![v0.2 Layers](docs/renders/android_emulator_v02_layers.png) | ![v0.2 Add Layer](docs/renders/android_emulator_v02_add_layer.png) | ![v0.2 Snap](docs/renders/android_emulator_v02_snap.png) |

### 에뮬레이터 검증 중 수정한 Android GPU 이슈
- `crates/dodo-render/src/gpu.rs`: `Limits::downlevel_defaults()` → `Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits())` (컴퓨트 미지원 GLES 3.0 어댑터 대응) 및 Android 단일 백엔드 인스턴스(Vulkan 우선 → GLES 폴백) 적용으로 `BufferQueueProducer: already connected` (`EGL_BAD_ALLOC`) 해결.
- `crates/dodo-render/src/shaders/scene_3d.wgsl`: OpenGL ES 3.00 비호환 `@interpolate(linear)` 제거.
- `crates/dodo-render/src/window.rs`: `resize()` 내 `Gpu::new` 중복 호출 제거 및 Vulkan 실패 시 표면 해제 후 GLES 단독 폴백 추가.
- `android/app/build.gradle.kts`: Compose BOM `2026.12.00` 요구사항에 맞춰 `compileSdk 37.1` 적용.

| Android 2D (에뮬레이터) | Android 3D (에뮬레이터) | Android 가로 회전 (에뮬레이터) |
|---|---|---|
| ![Android 2D](docs/renders/android_emulator_2d.png) | ![Android 3D](docs/renders/android_emulator_3d.png) | ![Android Landscape](docs/renders/android_emulator_landscape.png) |

## 구조

```text
crates/dodo-core             문서, 레이어, R*-Tree, 스냅, 편집·이력, DXF/JSON/STL/PDF, 돌출
crates/dodo-render           wgpu 2D/3D 패스. Android 창과 헤드리스 텍스처가 공유
crates/dodo-android-bridge   편집 세션, 렌더 스레드, 창 수명, JNI
android/                     Compose 앱 (com.dodocad.app)
scripts/                     Android 네이티브 빌드
design_preview/, docs/       Codex의 디자인 시안, 렌더링 스펙, 개발 요청서
```

```text
Compose UI ─ CadViewModel ─ CadNativeBridge ─ NativeBridge(JNI)
                                                  │ 명령 큐
SurfaceView ──────── ANativeWindow ────────▶ 렌더 스레드(세션마다 하나)
                                              Session(dodo-core) → Renderer(dodo-render)
```

- 2D 문서가 단일 원본입니다. 공간 인덱스와 메시는 문서에서 파생합니다.
- UI 스레드는 GPU를 기다리지 않습니다. 창 해제(`surfaceDestroyed`)와 세션 해제만 정리가 끝날 때까지 동기화합니다.
- 바뀐 것이 없으면 프레임을 그리지 않습니다.

### Codex → Claude 산출물

| Codex 설계 | 구현 |
|---|---|
| [개발 요청서](docs/handoff/CODEX_TO_CLAUDE_REQUEST.md) | 전체. JNI 계약 v1은 [NativeBridge.kt](android/app/src/main/java/com/dodocad/app/NativeBridge.kt)와 [jni_api.rs](crates/dodo-android-bridge/src/jni_api.rs) |
| [UI/UX 디자인 시스템](docs/design/UI_UX_DESIGN_SYSTEM.md) | `android/…/ui`, 입력 규칙은 [session.rs](crates/dodo-android-bridge/src/session.rs) |
| [렌더링 스펙](docs/design/rendering_spec.md) | [crates/dodo-render](crates/dodo-render/src) |
| [WGSL 초안](design_preview/shaders) | [통합 셰이더](crates/dodo-render/src/shaders) |
| [브라우저 시안](design_preview/index.html) | 샘플 도면은 [sample.rs](crates/dodo-core/src/sample.rs), 아이콘은 `CadIcons.kt` |

설계와 다르게 구현한 부분입니다.

- **캡 삼각분할**: lyon 대신 `spade`의 구속 들로네 분할을 씁니다. lyon은 y좌표가 같은 정점이 많으면(예: 볼트 홀 격자) T-접합을 만들어 메시가 수밀하지 않았습니다. 회귀 테스트는 `aligned_hole_grid_is_watertight`입니다.
- **곡선 연산**: kurbo 없이 선분·호 해석식으로 처리합니다. 지원 형상이 모두 선분과 원호이기 때문입니다.
- **유니폼 배치**: 그리드는 큰 좌표에서 정밀도를 지키도록 위상과 축 위치를 따로 받습니다. 2D 선분 인스턴스에는 miter 이음 벡터 두 개가 추가되어 56바이트입니다.
- **HUD 확장 키**: `docRevision`, `name`, `pending`, `badge`, `measure`, `loupe`, `lastError.id`, `zoomPxPerMm`, `entityCount`, `selectionSummary`, `showGrid`, `solidSummary`. 레이어 응답에는 `lineType`, `extrudable`, `entityCount`를 더했습니다. 계약의 기존 키는 그대로입니다.
- **레이어 속성**: `nativeToggleLayer`의 `property`에 `active`(현재 레이어 지정)를 더했습니다.
- **오류 코드**: 계약에 문서 전용 코드가 없어 `.dodo.json` 오류도 `DXF_IO`로 알립니다.

## 로컬 테스트 (SDK 불필요)

Rust 1.90 이상과 GPU가 있는 컴퓨터가 필요합니다. 헤드리스 렌더 테스트는 어댑터가 없으면 실패합니다.

```sh
cargo test --workspace
cargo run -p dodo-render --example render_previews -- docs/renders
```

`cargo test`도 `docs/renders/`의 PNG 두 장(1600×1000)을 다시 만들고 축·치수·홀·슬롯 내벽·숨은 엣지를 픽셀로 검사합니다.

밀집 도면의 연산 시간은 다음 명령으로 잽니다.

```sh
cargo run --release -p dodo-core --example measure_dense
```

PDF 샘플은 다음 명령으로 다시 만듭니다.

```sh
cargo run -p dodo-core --example export_pdf_preview -- docs/renders/Bracket_01.pdf
```

앱에 넣는 샘플 문서는 형식이나 샘플을 바꾼 뒤 다시 만듭니다.

```sh
cargo run -p dodo-core --example export_assets -- android/app/src/main/assets
```

## APK 빌드

### 1. 도구 설치

- JDK 17 이상
- [Android 명령줄 도구](https://developer.android.com/studio#command-line-tools-only) 또는 Android Studio

```sh
export ANDROID_HOME="$HOME/Library/Android/sdk"
sdkmanager "platform-tools" "platforms/android-37.1" "build-tools/37.0.0" "ndk/29.0.14206865"
rustup target add aarch64-linux-android x86_64-linux-android
cargo install cargo-ndk
```

`sdkmanager`가 표시하는 라이선스는 직접 확인하고 동의해야 합니다.

### 2. 네이티브 라이브러리와 앱

```sh
./scripts/build-android-rust.sh
cd android
./gradlew :app:assembleDebug :app:testDebugUnitTest :app:lintDebug
./gradlew :app:connectedDebugAndroidTest   # 기기 또는 에뮬레이터 필요
```

스크립트는 `arm64-v8a`와 `x86_64`용 `libdodo_android_bridge.so`를 `android/app/src/main/jniLibs/`에 넣습니다. API 수준(26)과 NDK 버전은 `android/app/build.gradle.kts`에서 읽습니다. APK는 `android/app/build/outputs/apk/debug/`에 생깁니다.

### 사용한 버전

| 도구 | 버전 |
|---|---|
| Rust / cargo-ndk | 1.99.1 / 4.1.2 |
| wgpu / jni / dxf / rstar / spade | 31.0 / 0.22 / 0.6 / 0.14 / 2.15 |
| Gradle / AGP / Kotlin | 9.9.4 / 9.5.3 / 2.5.0 |
| Compose BOM | 2026.12.00 |
| compileSdk / minSdk / targetSdk | 37.1 / 26 / 37 |
| Android SDK / NDK / Build-Tools | `platforms/android-37.1` / `ndk/29.0.14206865` / `build-tools/37.0.0` |
| 검증 에뮬레이터 | `dodocad_arm64` (폰) · `dodocad_tablet_arm64` (Pixel Tablet `2560×1600 @ 320dpi`, API 37.0, Vulkan) |

Rust 의존성은 MIT 또는 Apache-2.0 계열이며, DWG를 읽는 `acadrust`만 MPL-2.0입니다. 내장 글꼴 Hack은 `epaint_default_fonts`에 포함된 것으로 별도 라이선스를 따릅니다. 배포 전에 전체 고지 목록을 만드세요.

## 입력

| 입력 | 2D | 3D |
|---|---|---|
| 한 손가락 | 손가락 48dp 위 십자선으로 조준, 떼면 확정. 선택 도구는 직접 탭하거나 드래그 | 오빗 |
| 두 손가락 | 팬, 핀치 줌 | 팬, 줌, 비틀어 회전 |
| 스타일러스 | 오프셋 없이 펜촉 위치, hover 미리보기 | 오빗 |

- 선택 상자는 왼쪽→오른쪽이면 완전히 포함된 형상만, 오른쪽→왼쪽이면 걸친 형상까지 고릅니다.
- 선을 그은 뒤 치수 배지를 누르면 방금 그은 선의 길이와 각도를 고칩니다. 절대 좌표는 `32,-8`, 상대 좌표는 `@5,10`입니다.
- 폴리선은 첫 점을 다시 찍으면 닫히고, 마지막 점을 다시 찍거나 도구를 바꾸면 열린 채로 확정됩니다.
- 옵셋, 모깎기, 모따기는 길이 입력으로 거리와 반경을 정합니다. 모깎기와 모따기의 기본값은 5mm입니다.
- 속성을 고치는 중에 선택이나 도구를 바꾸면 `계속 편집 / 변경 취소`를 묻습니다. 두 손가락 이동과 확대는 그대로 됩니다.

### 키보드 단축키

| 키 | 동작 |
|---|---|
| `Ctrl/Meta+Z`, `Ctrl/Meta+Shift+Z` · `Ctrl/Meta+Y` | 실행 취소, 다시 실행 |
| `Ctrl/Meta+A` | 전체 선택(2D) |
| `Ctrl/Meta+,` | 앱 설정 |
| `L` `P` `C` `A` `R` `T` | 선, 폴리선, 원, 호, 사각형, 문자 |
| `M` `S` `E` `K` | 이동, 배율, 연장(2D), 모따기(2D) |
| `J` `X` | 폴리선 결합, 분해(2D, 가능한 선택일 때) |
| `F` `G` `2` `3` | 맞춤, 그리드 스냅, 2D, 3D |
| `Del` · `Backspace`, `Esc` | 삭제, 뒤로 |

입력란에 글자를 넣는 동안에는 `Esc`만 도면에 전달합니다.

## 제한 사항

- **DXF**: `LINE`, `CIRCLE`, `ARC`, `LWPOLYLINE`, 2D `POLYLINE`, `TEXT`, `INSERT`, `MTEXT`, `ELLIPSE`, `SPLINE`, `HATCH`(ASCII)를 읽습니다. 바이너리 DXF의 `HATCH`는 경고 후 건너뜁니다. 치수는 선과 문자로 분해해 내보내며, 다중행 문자는 줄별 `TEXT`로 내보냅니다. 레이어의 정확한 색·잠금은 dodoCAD 확장 데이터로 보존하며 다른 프로그램에는 가장 가까운 색 번호로 보입니다.
- **PDF**: A4 한 장으로만 내보냅니다. 전체와 선택한 객체는 축소만 하고, 영역은 용지를 채우도록 확대할 수 있습니다. 한글과 기호는 시스템 글꼴의 벡터 외곽선으로 넣으며, 시스템 글꼴에도 없는 문자만 `?`로 바꾸고 경고합니다.
- **STL**: 형식에 단위 정보가 없습니다. 좌표는 mm입니다.
- **모깎기와 모따기**: 두 직선 또는 한 사각형·폴리선의 이웃한 직선 변만 지원합니다.
- **연장**: 치수와 문자는 경계로 쓰지 않습니다. 겹친 직선과 같은 원은 만나는 점이 없는 것으로 봅니다.
- **이력과 배열**: 실행 취소 200건, 배열 한 번에 추가 사본 500개가 상한입니다.
- **옵셋**: 변이 사라질 만큼 큰 거리는 거부합니다.
- **해치 윤곽**: 자동 3D 돌출 대상에서 제외합니다(기존 외곽선 중복 방지).
- **결합**: 끝점만 비교합니다. 중간에서 교차하는 선은 나누거나 잇지 않습니다.

## 오류 복구

- 실패한 편집이나 가져오기는 도면과 이력을 바꾸지 않습니다.
- 앱이 백그라운드로 가면 도면을 자동 저장하고 다시 열 때 복원합니다. 실행 취소 이력은 저장하지 않습니다.
- 자동 저장 파일이 손상됐으면 앱 내부 저장소에 `autosave.dodo.json.corrupt-<시각>-<고유값>`으로 옮겨 두고 샘플 도면을 엽니다. 기존 파일은 덮어쓰지 않습니다.
- 읽기 오류, 새 버전의 문서, 격리 실패처럼 손상으로 확정할 수 없으면 원본을 그대로 두고 그 세션의 자동 저장을 멈춥니다. 작업한 도면은 직접 저장하세요.
- `먼저 scripts/build-android-rust.sh를 실행하세요`: APK에 넣을 네이티브 라이브러리가 없다는 뜻입니다.
- `CAD 엔진을 시작하지 못했습니다`: 라이브러리의 ABI가 기기와 맞지 않거나 JNI 선언이 다릅니다. `adb logcat -s dodoCAD`로 확인하세요.
- 화면이 비면 홈으로 나갔다 돌아와 창을 다시 연결하세요. 도면은 유지됩니다.

## 참고자료

라이브러리와 모바일 CAD 조작 패턴은 [docs/REFERENCES.md](docs/REFERENCES.md)에 정리되어 있습니다.
