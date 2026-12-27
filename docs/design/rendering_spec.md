# dodo-render · 2D 제도와 3D 돌출 프리뷰

[디자인 토큰](UI_UX_DESIGN_SYSTEM.md) · [셰이더 원본](../../design_preview/shaders/) · [인계 계약](../handoff/CODEX_TO_CLAUDE_REQUEST.md)

## 실행 구조

[wgpu](https://github.com/gfx-rs/wgpu)의 Android Vulkan과 macOS Metal에서 동일한 장면 준비와 패스 인코더를 사용한다. 출력만 `Window(Surface)` / `Offscreen(Texture)`로 분리한다. UI는 입력·접근성·텍스트 HUD, Rust는 f64 도면, 스냅 판정, 카메라와 GPU 자원을 소유한다. 프레임마다 동일 revision의 읽기 전용 장면과 HUD를 사용한다.

- 표면 지원 목록에서 sRGB BGRA/RGBA와 FIFO를 우선한다. HEX는 CPU에서 선형 RGB로 변환하고 sRGB 타깃에서 한 번 인코딩한다. 비 sRGB 표면은 최종 합성 패스에서 변환한다.
- 색상 포맷의 4배 멀티샘플·resolve와 사용 깊이 포맷의 4배 지원 여부를 확인한다. 가능하면 4x MSAA → 단일 샘플 타깃 resolve, 불가능하거나 메모리 압박 시 전체 패스 1x, resolve 없음. 크기·모드·샘플 수가 바뀌면 attachment와 pipeline 키를 갱신한다.
- 2D는 배경 → 그리드 → 채움 → 선택 광채 → 실선·점선 → 치수 → 선택 상자 → 크로스헤어·마커 순서, 깊이 없음. 3D는 불투명 메시 → 깊이 비교 바닥 → 엣지 → HUD 순서. Compose 배지는 마지막에 합성한다. 루페는 오버레이 전 장면을 별도 작은 뷰포트로 다시 그린다.

## GPU 계약

모두 `@group(0) @binding(0)` uniform, `vs_main` / `fs_main`. 아래 오프셋은 byte 기준이다. 행렬은 glam 열 우선, 정렬 16, 동적 오프셋은 장치 요구 정렬로 올림한다. draw의 first_vertex는 0이다.

|파일|uniform 필드와 시작 오프셋|입력 / 드로|
|---|---|---|
|[grid.wgsl](../../design_preview/shaders/grid.wgsl)|Grid 112B · center 0, size_px 8, px_per_mm 16, target_px 20, axis_half_px 24, pad 28, background/minor/major/x_axis/y_axis 32/48/64/80/96|버텍스 버퍼 없이 TriangleList 3정점|
|[cad_2d.wgsl](../../design_preview/shaders/cad_2d.wgsl)|Camera 96B · clip_from_local 0, size_px 64, extra_px 72, pad 76, highlight 80|Instance 40B · location 0/1 Float32x2 양끝 0/8, 2 Float32x4 색 16, 3 Float32 폭 32, 4 Uint32 선택 36. TriangleStrip 4정점, cull 없음|
|[extrude_3d.wgsl](../../design_preview/shaders/extrude_3d.wgsl)|Scene 240B · mvp/model/normal_matrix 0/64/128, eye/light/albedo 192/208/224|Vertex 24B · location 0/1 Float32x3 위치/법선 0/12, Uint32 인덱스, TriangleList CCW|

### 적응형 그리드

가로·세로는 실측 px, 월드는 +Y 위, +Z 위쪽 돌출. 직교 화면의 픽셀 중심에서 `world = center + (fragXY − size/2) × (1,−1) / px_per_mm`. 배율과 뷰포트는 양수만 허용한다.

`e = log10(target_px / px_per_mm)`, 목표 32dp × density, `s = 10^floor(e)` mm. s와 10s 레벨 각각 minor 1칸, major 10칸으로 그리고 `smoothstep(0,1,fract(e))`로 혼합한다. 줌이 10배가 되면 간격은 1/10이다. 최근접 격자 거리로 1.1px까지 페이드한다. y=0은 빨강 X, x=0은 초록 Y, 반폭 기본 0.8px. 입력 Grid는 표시 페이드와 분리해 명시 간격을 잠근다.

대좌표에서는 CPU에서 f64 카메라 원점을 먼저 뺀다. 그리드 초안은 절대 중심을 받으므로 정밀도 한계 전에 100s 주기로 중심을 환산하고 실제 축 위치와 가시성을 별도 uniform으로 확장한다. 가짜 원점 반복을 회귀 검사한다.

### 2D 선과 피드백

- rstar 뷰포트 질의는 최대 선폭·마커 반경만큼 확장한다. 곡선은 최대 화면 오차 0.25px로 평탄화하고 퇴화 선분은 제거한다. 레이어와 스타일별로 배치하고 변경된 버퍼 구간만 쓴다.
- 양끝을 clip → NDC → 픽셀 방향으로 변환하고 수직 단위 벡터에 반폭을 곱해 양측으로 확장한다. clip 복귀 시 `2 / size_px × w`를 곱한다. 기본 외곽 2px, 보조 1px, 호버 +1px, 선택 +2px와 하부 +8px 18% 광채. 가장자리 1px alpha와 straight-alpha blending을 적용한다. 연결부 miter 한계 4배, 초과 시 bevel.
- 중심선 12/4/2/4px, 숨은선 6/4px. CPU 누적 화면 길이로 점선을 분할해 정점 경계에서도 위상을 유지한다. 치수는 보조선·양끝 9px 화살촉·문자 여백을 분리하고 숫자는 폰트 아틀라스로 출력한다.
- Window는 좌→우 파랑 `#529FFF` 실선과 12% 채움으로 완전 포함만, Crossing은 우→좌 초록 `#63ED99` 6/4px 점선과 12% 채움으로 포함·교차를 선택한다. AABB 후보를 실제 기하로 재판정한다.
- 스냅 마커와 오프셋 십자선은 별도 화면 좌표 배치로 줌과 무관하게 유지한다. 잠금 위치·형태·색·이탈 반경은 디자인 시스템을 공유한다. Compose가 오프셋을 재적용하지 않는다.

### 3D

[lyon](https://github.com/nical/lyon)으로 닫힌 외곽·구멍을 EvenOdd 삼각분할한다. 위 캡 +Z, 아래 캡 역순 −Z, 옆면은 루프 방향으로 바깥을 향하게 한다. 홀 벽은 홀 중심 방향이다. 모서리에서 정점을 분리하고 곡면만 법선을 보간한다. 높이 변경은 상면 정점과 벽만 갱신한다.

`MVP = projection × view × model`, normal_matrix는 model의 역전치, 월드 광원 방향 (0.4,−0.5,1). 중심을 바라보는 우수계 원근 카메라, 수직 FOV 40°, 고도 5~85°, 거리와 장면 반경으로 양수 near/far를 정한다. 깊이 범위 0~1, Depth24Plus 우선 또는 Depth32Float, clear 1, Less. Lambert 확산 + Z 법선 기반 Hemisphere + 시선 경계의 3제곱 림을 합산한다.

바닥은 픽셀 광선과 z=0 평면 교차로 그리드를 평가하고 원거리 페이드, 모델 뒤에만 그린다. 와이어는 실제 윤곽과 날카로운 모서리만 별도 쿼드로 그린다. LessEqual, 깊이 쓰기 끔, 작은 카메라 방향 bias로 깜박임을 막는다. 모바일에서 polygon line 기능을 요구하지 않는다.

## 수명과 장애 복구

[wgpu-in-app](https://github.com/jinleili/wgpu-in-app)의 통합 구조, [NDK 창 참조](https://developer.android.com/ndk/reference/group/native-activity#anativewindow_fromsurface), [SurfaceHolder.Callback](https://developer.android.com/reference/android/view/SurfaceHolder.Callback)을 따른다.

1. AndroidView의 SurfaceView 콜백에서 세대 번호를 올린다. JNI 진입 중 `ANativeWindow_fromSurface`로 참조 하나를 취득하고 null을 검사한다. 원시 핸들은 RAII 소유자의 수명 안에서만 사용한다. JNIEnv와 local ref를 다른 스레드로 전달하지 않는다.
2. 전용 렌더 스레드가 Surface 생성·configure·acquire·submit·present를 직렬화한다. 0 크기는 중지하고 양수 변경 시 기존 프레임을 반환한 뒤 재구성한다. Timeout은 건너뛰고 Outdated/Lost는 유효한 창에서 재구성, OOM은 중지 후 오류 표시한다.
3. destroyed 진입 즉시 해당 세대 예약을 막고 대기 큐의 낡은 작업을 버린다. 진행 프레임과 뷰 → Surface → `ANativeWindow_release` 순으로 정리하고 완료 응답을 받은 후 콜백을 반환한다. 렌더 스레드는 UI 응답을 기다리지 않는다. 중복 해제는 무시한다.
4. 문서·카메라는 유지하고 재생성 시 새 창을 연결한다. 최종 destroy는 미해제 창까지 정리하고 스레드를 join한다.

## 성능 및 재현

60fps 목표 16.67ms. 입력·인덱스 2ms, 장면 갱신·명령 인코딩 3ms, GPU 8ms, 합성·여유 3.67ms를 계획한다. 정지 시 dirty 프레임만 요청한다. 기준 Android 기기의 모델·해상도·샘플 수·발열을 기록하고 5초 예열 후 30초 팬·핀치·오빗 각각 P50/P95, 누락 프레임과 메모리를 기록한다. P95 16.67ms 초과 시 광채 → MSAA 순으로 줄여 재측정한다. 목표치는 실측 전이다.

Metal 헤드리스는 1600×1000 RGBA8UnormSrgb, 고정 카메라와 높이 18mm, 1x 기준으로 렌더한다. COPY_SRC에서 256B 정렬 행으로 복사하고 map 완료 후 패딩을 제거해 PNG를 저장한다. 배경·축·홀·엣지 ROI와 비어 있지 않은 픽셀 비율을 비교한다. 4x는 지원 장치에서 추가 검사한다. 어댑터 미발견은 미검증으로 보고한다. WGSL 초안은 그리드·선분·불투명 메시만 제공하며 패스 결합과 나머지 오버레이는 Phase 2 대상이다.
