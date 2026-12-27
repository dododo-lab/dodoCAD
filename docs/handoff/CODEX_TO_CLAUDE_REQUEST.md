# dodoCAD 공식 개발 요청서

**발신** Codex · UI/UX 및 렌더링 설계 담당  
**수신** Claude · Rust 커널, GPU 및 Android 구현 담당  
**대상** Android `com.dodocad.app` · 2D 정밀 작도 우선, 닫힌 단면의 3D 돌출 확인

Claude에게 아래 순서로 구현을 요청합니다. 각 단계의 테스트와 증빙을 남기고 미검증 환경을 명시해 주세요. 2D 문서를 단일 원본으로 유지하고 프리뷰 메시는 파생 데이터로 관리해 주세요.

## 기준 자료와 범위

- [docs/REFERENCES.md](../REFERENCES.md)에서 라이브러리 후보와 모바일 패턴을 확인한다. [kurbo](https://github.com/linebender/kurbo)로 곡선 연산, [rstar](https://docs.rs/rstar/)로 후보 질의, [dxf](https://docs.rs/dxf/)로 교환 형식, [lyon](https://github.com/nical/lyon)으로 캡 생성을 분리한다. 의존성 버전과 라이선스는 채택 시 기록한다.
- [docs/design/UI_UX_DESIGN_SYSTEM.md](../design/UI_UX_DESIGN_SYSTEM.md)를 입력·접근성·시각 상태의 기준으로, [docs/design/rendering_spec.md](../design/rendering_spec.md)를 버퍼·패스·수명의 기준으로 사용한다.
- [design_preview/index.html](../../design_preview/index.html)을 로컬에서 열어 [styles.css](../../design_preview/styles.css)와 [app.js](../../design_preview/app.js)의 세 프레임, 레이어, 슬롯과 돌출을 비교한다. Canvas는 직교 투영과 단면 누적으로 시각화한 샘플이다. 실제 기하 연산은 커널에서 구현한다.
- [grid.wgsl](../../design_preview/shaders/grid.wgsl), [cad_2d.wgsl](../../design_preview/shaders/cad_2d.wgsl), [extrude_3d.wgsl](../../design_preview/shaders/extrude_3d.wgsl)을 `crates/dodo-render`에 통합한다. Naga 30.0.2 단독 파싱과 유효성 검사를 통과한 초안이다. 선택한 wgpu 버전으로 파이프라인 생성과 실제 출력까지 검증한다.

## Phase 1 · Cargo Workspace 및 `crates/dodo-core`

1. 루트 workspace에서 순수 Rust 코어를 분리한다. 안정 ID, 단위 mm, f64 좌표, serde 문서 버전, Layer, Entity, Selection, Camera2D와 glam 기반 Camera3D를 정의한다. 선·폴리선·원·호·텍스트·치수와 가시성·잠금·활성 레이어를 지원한다.
2. rstar AABB 인덱스를 생성·변경·삭제·이력 복원과 동기화한다. 화면 반경을 월드로 환산하고 정밀 교차·포함 판정 및 Endpoint/Midpoint/Center/Quadrant/Intersection/Perpendicular/Grid 후보를 계산한다. Ortho와 Polar는 상호 배타적이며 기준점으로부터 구속한 후 후보와의 일치 여부를 검사한다. 손가락 오프셋을 단 한 번 적용한다.
3. 작도와 이동·복사·회전·옵셋·자르기·모깎기·삭제를 가역 명령으로 구현한다. 복합 명령은 원자적으로 커밋한다. 세션 내 Undo/Redo 횟수 상한을 두지 않고 델타와 체크포인트로 메모리를 관리한다. 새 커밋만 redo 분기를 지운다.
4. DXF LINE/CIRCLE/ARC/LWPOLYLINE/TEXT, 레이어·단위 읽기/쓰기를 구현한다. 미지원 항목과 손실은 목록으로 반환하고 실패 시 원본을 보존한다. `.dodo.json`은 버전·ID·카메라·도면을 보존하고 로드 후 인덱스를 재구성한다.
5. 폐곡선의 자기 교차·열린 끝·퇴화·비양수 높이를 거부한다. 홀을 뺀 캡과 반대 방향 내벽을 생성하고 삼각형 법선과 수밀성을 검사해 binary STL로 내보낸다. STL 수치는 mm로 기록하고 단위 메타데이터가 없음을 UI에 표시한다.
6. `Bracket_01` 표준 샘플은 원점 중심 160×90mm, 모서리 네 곳 12×12 모따기, 홀 중심 (±60, ±25), 관통 Ø14, 표시용 동심원 Ø22, 중앙 관통 슬롯 70×22(반원 중심 x=±24, y=0), 높이 18mm다. 동심원과 중심선·치수는 절삭에서 제외한다.

**수용 기준** · `cargo test -p dodo-core` 통과. 좌표 왕복 오차 ≤1e−6mm를 샘플 범위에서 검증한다. 모든 스냅과 펜 오프셋, Window/Crossing 차이, 잠긴 레이어 제외, 1만 회 실행·Undo·Redo 후 ID/인덱스 일치, DXF/JSON 재로드, 잘못된 파일의 롤백을 검사한다. 샘플 단면적 `160×90 − 4×72 − 48×22 − π×(11² + 4×7²)`에 높이를 곱한 값과 메시 부피 오차 0.5% 이내, 위치 용접 후 각 무방향 변에 두 면이 연결되어야 한다.

## Phase 2 · `crates/dodo-render` 및 `crates/dodo-android-bridge`

- Window Surface와 Headless Offscreen이 동일한 wgpu 패스를 공유하게 한다. 2D 적응형 그리드·레이어·강조·치수·스냅·루페와 3D 깊이·바닥·광원·엣지를 구현한다. 4x/1x 분기를 모두 검사한다.
- `render_previews` 예제를 만들어 저장소 루트에서 아래 명령으로 `docs/renders/preview_2d.png`와 `docs/renders/preview_3d.png`를 생성한다. 샘플, 고정 시점, Metal 어댑터, 포맷, 해상도와 테스트 로그를 함께 보고한다.
- bridge는 Android cdylib `libdodo_android_bridge.so`, 호스트 테스트용 rlib으로 구성한다. Android 전용 의존성은 cfg로 분리한다. [jni-rs](https://github.com/jni-rs/jni-rs)와 `ANativeWindow_fromSurface`, AndroidNdkWindowHandle을 연결한다. 세대별 해제 장벽과 오래된 핸들 거부를 테스트한다.

```sh
cargo test -p dodo-render
cargo test -p dodo-android-bridge
cargo run -p dodo-render --example render_previews -- docs/renders
```

**수용 기준** · WGSL 및 바인딩 오류 0건, 두 PNG가 1600×1000이고 2D 축·치수와 3D 내벽·슬롯이 보인다. 깊이 뒤 엣지 누출과 비어 있는 출력은 실패다. 창 없음·0 크기·재연결·중복 destroy 테스트에서 참조 누수가 없어야 한다. 호스트 모의 테스트와 실제 Android 수명 검증을 별도 보고한다.

## JNI 계약 v1

`com.dodocad.app.NativeBridge` Kotlin object의 인스턴스 메서드로 등록한다. `JNI_OnLoad`에서 RegisterNatives 사용을 권장한다. Long은 jlong, Int는 jint, Float는 jfloat, Double은 jdouble, Boolean은 jboolean, String은 jstring, ByteArray는 jbyteArray, Surface는 jobject, Unit은 void다. 시간은 ns, Surface 좌상단 기준 물리 px, density는 px/dp다.

```kotlin
package com.dodocad.app

import android.view.Surface

object NativeBridge {
    init { System.loadLibrary("dodo_android_bridge") }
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
}
```

- 양수 handle은 동기화된 레지스트리 ID다. create 실패는 0, 이미 해제한 destroy는 무시한다. panic이 JNI 경계를 넘지 않게 한다. Unit 명령은 같은 세션 큐 순서로 처리하고 오류는 HUD에 게시한다. surfaceDestroyed와 destroy는 정리 완료까지 동기화한다.
- tool은 `select|line|polyline|circle|arc|rectangle|move|copy|rotate|offset|trim|fillet|delete|distance|angle|radius|area|extrude|orbit|fit`, mode는 `2d|3d`. kind는 `endpoint|midpoint|center|quadrant|intersection|perpendicular|grid|ortho|polar`. enabled는 목표값이다. property는 `visible|locked`. field는 `length|angle|absolute|relative|height`이며 value는 `"70"`, `"45"`, `"32,-8"`, `"@5,10"`, `"18"` 형식이다. 높이 슬라이더는 프레임당 최신값만 제출하고 한 드래그를 한 이력으로 묶도록 확장한다.
- SAF 스트림은 Kotlin이 소유한다. 바이너리는 IO 스레드에서 전달하고 export 실패 시 null과 HUD 오류를 반환한다. JSON 문서 저장·복원은 추가 `nativeExportDocument(handle: Long): ByteArray?` / `nativeImportDocument(handle: Long, data: ByteArray): String`으로 연결한다.

### JSON 스키마와 예시

UTF-8 JSON, 키는 아래 표기 고정. 이벤트는 actionMasked를 `down|pointerDown|move|pointerUp|up|cancel|hover`로 매핑한다. changedId는 전환 포인터 또는 −1, pointers는 up 대상까지 포함한 배열이다. id는 Int, tool은 `finger|stylus|eraser|mouse|unknown`, 좌표와 pressure는 유한 실수다.

```json
{"version":1,"action":"move","changedId":-1,"timeNs":182000000,"pointers":[{"id":2,"tool":"stylus","xPx":424.5,"yPx":310,"pressure":0.62}]}
```

모든 String 응답은 `version:Int`, `ok:Boolean`, `revision:Long`, `data:object|null`, `warnings:string[]`, `error:object|null` 필수다. revision은 세션 상태 변경 시 증가한다. 성공 시 error는 null, 실패 시 data는 null이다. 알 수 없는 추가 키는 무시하고 지원하지 않는 버전은 거부한다. HUD와 레이어는 revision이 일치할 때 합친다.

```json
{"version":1,"ok":true,"revision":42,"data":{"mode":"2d","tool":"line","unit":"mm","cursor":{"x":60,"y":25,"xPx":810,"yPx":230},"snap":{"kind":"center","entityId":8},"enabledSnaps":["center","endpoint"],"selection":[],"dimension":{"field":"length","value":"70"},"heightMm":18,"canUndo":true,"canRedo":false,"dirty":true,"haptic":{"id":17,"kind":"snap"},"lastError":null},"warnings":[],"error":null}
```

HUD의 cursor, snap, dimension, haptic, lastError는 부재 시 null이다. cursor.x/y와 heightMm은 mm 실수다. selection은 Long 배열, grid의 entityId는 null이다. haptic.kind는 `snap|tool|confirm|delete|reject`이며 Kotlin은 같은 id를 재생하지 않는다. lastError는 아래 error와 같은 구조다.

```json
{"version":1,"ok":true,"revision":42,"data":{"activeId":1,"layers":[{"id":1,"name":"외곽","color":"#DCEAFA","visible":true,"locked":false}]},"warnings":[],"error":null}
```

레이어 ID는 양수 Long, activeId는 대상 없을 때 null, color는 sRGB #RRGGBB다. 치수 제출·가져오기·레이어 변경은 공통 성공 또는 실패 응답을 사용한다.

```json
{"version":1,"ok":true,"revision":43,"data":{"changed":true},"warnings":[],"error":null}
```

```json
{"version":1,"ok":false,"revision":43,"data":null,"warnings":[],"error":{"code":"INVALID_DIMENSION","message":"길이는 양수여야 합니다","field":"length"}}
```

code는 `INVALID_HANDLE|INVALID_DIMENSION|INVALID_EVENT|UNSUPPORTED_VERSION|LAYER_LOCKED|NOT_FOUND|DXF_IO|INVALID_PROFILE|SURFACE_LOST|INTERNAL` 중 하나, message는 사용자용 문자열, field는 문자열 또는 null이다. 실패한 편집은 문서와 이력을 변경하지 않는다.

## Phase 3 · Android 앱 및 재현 가능한 빌드

- `android/`에 settings, 루트·app Gradle Kotlin DSL, Gradle Wrapper, Manifest, 리소스, Compose Material 3 테마와 Activity, ViewModel, AndroidView(SurfaceView), NativeBridge, 테스트를 포함한다. 패키지·namespace·applicationId를 일치시킨다.
- Choreographer로 필요한 프레임만 예약하고 UI 스레드에서 GPU 대기와 파일 처리를 피한다. 회전 시 세션 유지, 백그라운드 정지·복귀, 펜 hover, 두 손가락 중재, 햅틱 중복 방지, 키패드, 레이어 시트와 SAF 가져오기/저장을 연결한다.
- `scripts/build-android-rust.sh`는 실행 위치와 무관하게 루트를 계산하고 SDK/NDK·rustup 타깃·[cargo-ndk](https://github.com/bbqsrc/cargo-ndk)를 점검한다. arm64-v8a와 x86_64용 .so를 `android/app/src/main/jniLibs/<abi>/`에 생성한다. minSdk와 NDK API를 일치시키고 오류 시 즉시 실패한다.
- `README.md`에 검증된 도구 버전, 초기 설정, ABI, 실행·테스트·PNG 생성, 입력법, DXF 한계, 오류 복구와 실제 확인 기기를 기록한다.

```sh
cargo test --workspace
./scripts/build-android-rust.sh
cd android
./gradlew :app:assembleDebug :app:testDebugUnitTest :app:lintDebug
./gradlew :app:connectedDebugAndroidTest
```

**수용 기준** · 새 체크아웃에서 위 절차로 APK 생성, 두 ABI 라이브러리 포함과 JNI 로드 확인. 세로·가로·태블릿에서 샘플 열기 → 스냅 작도 → 치수 확정 → 레이어 잠금 → Undo/Redo → DXF 재열기 → 3D 오빗·높이 변경 → STL 저장을 검증한다. 회전·홈 복귀 20회 동안 검은 화면·충돌·창 누수와 문서 유실이 없어야 한다. 실기기에서 펜과 햅틱, 60fps 목표를 별도 측정한다.

**회신 요청** · Phase별 변경 파일, 실행 명령과 결과, 두 PNG 경로, APK 경로, 기기·GPU·프레임 시간, 미확인 항목 및 재현 절차를 구분해 전달해 주세요.
