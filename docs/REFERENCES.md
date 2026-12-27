# dodoCAD 오픈소스 및 기술 참고자료

본 문서는 웹 검색 및 GitHub 오픈소스 생태계 조사를 바탕으로 **dodoCAD** (Android용 Rust 기반 2D 정밀 CAD + 3D 돌출 프리뷰 앱) 설계·개발 시 참고하는 핵심 저장소, 크레이트 및 모바일 UX 패턴을 정리한 문서입니다.

---

## 1. Rust CAD 애플리케이션 및 기하 커널

| 프로젝트 / 크레이트 | 링크 | 핵심 역할 및 참고 포인트 |
|---|---|---|
| **OpenCADStudio** (`HakanSeven12/OpenCADStudio`) | https://github.com/HakanSeven12/OpenCADStudio | `wgpu` 기반 크로스플랫폼 2D/3D CAD 아키텍처, DWG/DXF 및 STEP 입출력 구조 참고 |
| **DraftCraft** (`DraftCraft-DEV/DraftCraft`) | https://github.com/DraftCraft-DEV/DraftCraft | Pure Rust 2D 드래프팅 + 3D 모델링 도구 구조 참고 |
| **CADKernel** (`kernalix7/CADKernel`) | https://github.com/kernalix7/CADKernel | 모듈형 Rust CAD 커널, STEP/DXF 연동 및 견고한 기하 연산 참고 |
| **cadr** (`ml-rust/cadr`) | https://github.com/ml-rust/cadr | 향후 B-Rep 3D 솔리드/불리언/필렛 확장을 위한 Pure Rust 커널 참고 |
| **kurbo** (`linebender/kurbo`) | https://github.com/linebender/kurbo | 고정밀 2D 곡선·라인·원·호·베지어·오프셋·교차·길이/바운딩박스 수학 엔진 |
| **rstar** (`georust/rstar`) | https://crates.io/crates/rstar | R*-Tree 공간 인덱싱 — 엔티티 히트 테스트, 윈도우/크로싱 선택, 뷰포트 컬링 |
| **lyon** (`nical/lyon`) | https://github.com/nical/lyon | 2D 벡터 패스 및 닫힌 폴리곤의 GPU 삼각분할(tessellation), 3D 돌출 상/하면 캡 생성 |
| **dxf** (`ixmilia/dxf-rs`) | https://crates.io/crates/dxf | 순수 Rust DXF (R12~2018) 파싱 및 내보내기 (Line, Circle, Arc, LwPolyline, Text, Layer) |
| **acadrust** (`hakanaktt/acadrust`) | https://github.com/hakanaktt/acadrust | 향후 DWG 바이너리 확장 시 참고 가능한 순수 Rust DXF/DWG 라이브러리 |

---

## 2. Rust 렌더링 및 Android 브리지

| 프로젝트 / 크레이트 | 링크 | 핵심 역할 및 참고 포인트 |
|---|---|---|
| **wgpu** (`gfx-rs/wgpu`) | https://github.com/gfx-rs/wgpu | Vulkan(Android) / Metal(macOS 헤드리스 테스트) / GLES 추상화 GPU 렌더링 백엔드 |
| **wgpu-in-app** (`jinleili/wgpu-in-app`) | https://github.com/jinleili/wgpu-in-app | Android `SurfaceView` → JNI `ANativeWindow_fromSurface` → `raw-window-handle` → `wgpu::Surface` 통합 표준 패턴 |
| **app-surface** | https://lib.rs/crates/app-surface | `wgpu-in-app`에서 추출된 네이티브 서피스 헬퍼 구조 참고 |
| **vello** (`linebender/vello`) | https://github.com/linebender/vello | 향후 초대형 벡터 도면 GPU 컴퓨트 래스터라이저 확장 참고 |
| **jni** (`jni-rs/jni-rs`) | https://github.com/jni-rs/jni-rs | Kotlin/JVM ↔ Rust 안전 JNI 바인딩 |
| **raw-window-handle** | https://github.com/rust-windowing/raw-window-handle | `AndroidNdkWindowHandle` 기반 플랫폼 독립 서피스 핸들 전달 |
| **cargo-ndk** (`bbqsrc/cargo-ndk`) | https://github.com/bbqsrc/cargo-ndk | Android ABI(`arm64-v8a`, `x86_64` 등) 크로스 빌드 및 `jniLibs/` 자동 배치 |
| **uniffi-rs** (`mozilla/uniffi-rs`) | https://github.com/mozilla/uniffi-rs | 향후 상태/API 표면 확대 시 자동 Kotlin 바인딩 생성 대안 참고 |

---

## 3. 모바일 CAD UI/UX 참고 패턴

Shapr3D, AutoCAD Mobile, Onshape Mobile의 검증된 터치 CAD 인터랙션 패턴을 반영한다.

1. **오프셋 크로스헤어 (Fat Finger 보정)**
   - 손가락 터치 지점이 화면을 가리는 문제(~40–50px occlusion)를 해결하기 위해 터치 위치 위쪽에 정밀 십자선 커서와 좌표/스냅 루페 배지를 띄워 실제 스냅 지점을 가리지 않게 설계.
2. **오브젝트 스냅(OSNAP) + 햅틱 피드백**
   - Endpoint(초록 사각형), Midpoint(시안 삼각형), Center(주황 원), Quadrant(보라 다이아), Intersection(노랑 X), Perpendicular(직각 표시), Grid, Ortho/Polar 추적.
   - 스냅 잠금 순간 `HapticFeedbackConstants.CLOCK_TICK` / `CONFIRM` 햅틱을 발생시켜 시각+촉각 이중 확인 제공.
3. **썸존(Thumb-Zone) 하단 컨텍스트 툴바**
   - 한 손/양손 파지 시 엄지가 닿는 하단에 Draw / Edit / Measure / 3D 탭 배치.
   - 엔티티 선택 시 편집 명령(Move/Copy/Rotate/Offset/Trim/Fillet/Delete)으로 즉시 반응형 전환.
4. **하이브리드 정밀 입력 HUD**
   - 자유 드래그로 스케치한 뒤, 플로팅 치수 배지를 탭해 전용 미니 숫자 키패드(길이, 각도, 절대 `x,y`, 상대 `@dx,dy`)로 정확한 치수를 즉시 확정.
5. **멀티터치 제스처 & 스타일러스 분리**
   - 1핑거: 도구 입력 / 선택 / 박스 선택(좌→우 파란 포함 Window, 우→좌 초록 교차 Crossing).
   - 2핑거: 핀치 줌 & 팬(2D), 오빗 회전 & 팬/줌(3D 프리뷰).
   - 스타일러스(S-Pen 등 `TOOL_TYPE_STYLUS`): 정밀 드로잉 전용, 터치는 내비게이션 우선 처리 가능.
6. **Android `SurfaceView` 라이프사이클 안전성**
   - Jetpack Compose UI 스레드와 분리된 `SurfaceView`에서 `wgpu` 렌더링 수행.
   - 화면 회전/백그라운드 전환(`surfaceDestroyed`) 시 OS가 `ANativeWindow`를 해제하기 전에 반드시 `wgpu::Surface`를 드롭하고 `surfaceCreated`에서 재생성.
