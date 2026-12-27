# dodoCAD v0.4 브랜드·실행 모션·인쇄 기준

## 1. Do + CAD

![브랜드 엠블럼](brand/dodocad_logo.svg)

[투명 마크](brand/dodocad_logo_mark.svg)의 D는 열린 브래킷이다. 끊긴 좌상단에 5×5 기준점을 놓고 오른쪽 곡면을 o의 외경과 같은 바닥선 y=60에 맞춘다. o는 중심 (68,50), 외경 20, 코어 지름 5의 동심 홀이다. 위쪽 치수선과 아래쪽 CAD 양옆의 짧은 바가 한 세트를 이룬다. CAD는 글꼴에 의존하지 않는 제도 문자다.

|기능|색상과 사용법|
|---|---|
|배경|Android canvas #0F141B. 512 정사각형은 #131B26 → #0F141B → #0B0F15, 24/96 px 격자와 네 귀퉁이 십자선|
|D·CAD|#DCEAFA, 각각 굵기 5와 2.6|
|o|#50E4CF, 링 굵기 4.5와 채운 코어|
|기준점·치수선·바|#71CEFF, 선 굵기 1.5와 2|

- 런처는 108×108, 중심 (54,54), 안전 반경 33이다. Chrome에서 2160×2160 투명 렌더의 알파가 0보다 큰 픽셀을 108 좌표로 환산했을 때 최대 반경 약 30.59였다. 스트로크까지 포함해 2.3 이상 여유를 유지한다.
- 512판은 중심을 (256,256)으로 옮겨 7배 확대한다. 헤더는 같은 마크를 viewBox="28 28 52 52"로 잘라 쓴다. 두 확대 방식 모두 런처 적용 금지. 런처에는 배경·마스크·그리드·그림자를 굽지 않는다.
- 기존 adaptive-icon의 background는 @color/canvas, foreground와 monochrome은 @drawable/ic_launcher_foreground를 유지한다. 테마 아이콘은 같은 알파 마스크에 시스템 단색을 적용한다. 별도 단색 파일이 필요하면 불투명 색만 흰색으로 교체하고 링 내부와 D의 틈은 투명하게 둔다.

### Android 포어그라운드 원본

android/app/src/main/res/drawable/ic_launcher_foreground.xml에 적용할 값이다. 선 끝은 기본 butt, 조인은 round다.

```xml
<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="108dp" android:height="108dp" android:viewportWidth="108" android:viewportHeight="108">
    <path android:fillColor="#00000000" android:strokeColor="#DCEAFA" android:strokeWidth="5" android:strokeLineJoin="round"
        android:pathData="M39 37.5H43C49 37.5 53 41.5 53 47.5S49 57.5 43 57.5H33.5V43"/>
    <path android:fillColor="#71CEFF"
        android:pathData="M31 35H36V40H31Z"/>
    <path android:fillColor="#00000000" android:strokeColor="#71CEFF" android:strokeWidth="1.5" android:strokeLineJoin="round"
        android:pathData="M59 36H76M59 33.5V38.5M76 33.5V38.5"/>
    <path android:fillColor="#00000000" android:strokeColor="#50E4CF" android:strokeWidth="4.5" android:strokeLineJoin="round"
        android:pathData="M68 42.25A7.75 7.75 0 1 1 68 57.75A7.75 7.75 0 1 1 68 42.25Z"/>
    <path android:fillColor="#50E4CF"
        android:pathData="M68 47.5A2.5 2.5 0 1 1 68 52.5A2.5 2.5 0 1 1 68 47.5Z"/>
    <path android:fillColor="#00000000" android:strokeColor="#DCEAFA" android:strokeWidth="2.6" android:strokeLineJoin="round"
        android:pathData="M46 65H40L38 67V71L40 73H46M49 74L53 65H55L59 74M50.5 71H57.5M63 65H68L70 67V71L68 73H63Z"/>
    <path android:fillColor="#00000000" android:strokeColor="#71CEFF" android:strokeWidth="2" android:strokeLineJoin="round"
        android:pathData="M31 69H34M74 69H77"/>
</vector>
```

## 2. LaunchSplashOverlay.kt

시스템 시작 화면 종료 후 첫 Compose 프레임을 0 ms로 둔다. 배경은 처음부터 불투명하다. 중앙 마크는 52단위 창을 160 dp에 맞추고 바로 아래에 32 sp 굵은 dodoCAD를 놓는다. 좁거나 낮은 창에서는 여백을 남기며 함께 축소한다.

|구간(ms)|그리기와 합성|이징|
|---|---|---|
|0–220|24 dp 격자와 중앙 두 축을 0→1로 점화. 스카이 불투명도는 격자 7%, 축 31%|E|
|150–620|D 150–620, 링 320–620을 각각 길이 0→100%로 그린다. 기준점 150–270, 치수선 320–500 페이드인|E|
|440–620|코어를 홀 중심에서 440/530/620 ms에 0.6/1.35/1배, 알파 0/1/1로 펄스|S, 각 절반|
|520–820|CAD·바는 로컬 y +4→0, 워드마크는 +4 dp→0, 알파 0→1|E|
|820–1100|이미 그린 작업 화면 위에서 오버레이 전체 알파 1→0 후 제거|S|

E = CubicBezierEasing(0.2f,0f,0f,1f), S = CubicBezierEasing(0.42f,0f,0.58f,1f). 코어는 두 번째 단계에 포함한다. 한 개의 Animatable(0f)을 tween(1100, easing = LinearEasing)으로 1100f까지 진행한다. 각 구간의 (t−시작)/길이를 0…1로 제한한 뒤 해당 이징을 한 번 적용한다. 60 Hz 기준 약 66 프레임이며 프레임 수로 시간을 누적하지 않는다.

- Canvas에서 원본 Path와 PathMeasure를 캐시한다. D와 링은 각각 독립된 단일 윤곽이다. 매 프레임 출력 Path를 reset하고 getSegment(0f, length * p, dst, true)를 호출한다. 완주 시 원본으로 교체한다. 여러 윤곽인 CAD는 통째로 이동한다.
- MainActivity.onCreate에서 프로세스당 최초 1회만 원자적으로 소비한다. savedInstanceState 복원·감소 모션·초기화 실패도 소비 처리한다. remember만으로 재생 여부를 관리하지 않는다. 회전·멀티윈도 재생성·복귀는 생략한다.
- CadScreen을 항상 먼저 구성하고 Box 마지막 자식에 오버레이를 얹는다. Surface 생성과 렌더를 기다리거나 중단하지 않는다. 오버레이만 graphicsLayer로 페이드한다. 첫 프레임이 늦으면 canvas 색을 유지하고 첫 present 지연을 기록한다.
- 전체 화면 탭, 접근성 ‘건너뛰기’, ON_STOP, 실패 시 즉시 오버레이를 제거하고 애니메이션을 취소한다. 스킵 포인터는 끝까지 소비한다. 실행 중 배경 터치·단축키를 막는다. Settings.Global.ANIMATOR_DURATION_SCALE이 0이면 최초 표시부터 생략한다. 재생 도중 0으로 바뀌면 즉시 종료한다. 시스템 배율을 중복 적용하지 않는다.
- 웹 시안은 ‘모션 미리보기’로 반복 실험할 수 있다. 탭·Esc로 닫고 prefers-reduced-motion: reduce에서는 생략한다.

## 3. 벡터 PDF 1.4

한 페이지, 좌하단 원점, +Y 위, 1 mm = 72/25.4 pt. 표시 엔티티의 주석 포함 모델 범위가 폭 > 높이면 297×210 mm, 그 외 210×297 mm다. 빈 도면은 세로 1:1이다. 카메라·뷰 모드·선택과 무관한 2D 도면을 출력한다.

|구역|종이 mm 기준 좌표 (W, H는 용지 폭과 높이)|
|---|---|
|외곽|각 변에서 중심선 12 안쪽, 0.35 단일 실선|
|표제란|[W−116,W−12] × [12,36], 104×24. 우측과 하단은 프레임 공유. 내부선 0.18|
|상단 행 y=24…36|왼쪽 76에 Document.name, 오른쪽 28에 dodoCAD|
|하단 행 y=12…24|폭 26씩 네 칸에 1:X, mm, Layers N, Entities M. N은 표시 레이어 수, M은 출력 엔티티 수|
|작도 영역|[18,W−18] × [42,H−18]. 표제란 위 6 간격 확보. 주석·화살촉·선폭을 포함해 중앙 정렬|

표제란은 좌우 패딩 2 mm, 도면명·브랜드 10 pt, 나머지 8 pt. 빈 이름은 Untitled, 긴 이름은 글자 폭을 재고 끝에 ...을 붙인다. 축척은 실제 변환과 일치시킨다. 계산과 파일 계약은 [구현 요청서](../handoff/CODEX_TO_CLAUDE_REQUEST_V4.md)를 따른다.

### 백지용 잉크

레이어 RGB를 아래 표와 먼저 대조한다. 배경은 백지이고 격자와 화면 보조 UI는 출력하지 않는다.

|레이어|화면|인쇄|
|---|---|---|
|외곽|#DCEAFA|#172333|
|볼트 홀|#71CEFF|#14547A|
|중심선|#F1B971|#834608|
|치수|#50E4CF|#006355|
|숨은선|#ACBBD0|#495563|
|보조선|#C19AFF|#563889|
|해치|#EB96CF|#802755|
|주석|#FFF28C|#654D00|

사용자 RGB는 8비트 sRGB에서 Y′=0.2126R+0.7152G+0.0722B를 계산한다. Y′>100이면 각 채널에 100/Y′를 곱해 반올림하고 나머지는 유지한다. 채널을 255로 나눠 RG와 rg에 동일 적용한다. 외곽 형상 0.25 mm, 기타 0.18 mm. 선폭과 대시는 종이에서 고정한다. Continuous는 [] 0 d, Center는 [6 3 1.5 3] 0 d, Hidden은 [4 3] 0 d (pt)다.
