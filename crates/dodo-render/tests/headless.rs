//! 실제 GPU로 렌더한 픽셀을 검사한다. 어댑터가 없으면 통과시키지 않고 실패로 보고한다.

use dodo_core::{Camera2D, Camera3D, Document, Editor, Geometry, Vec2};
use dodo_render::offscreen::{Image, Offscreen};
use dodo_render::preview::{HEIGHT, Preview, WIDTH};
use dodo_render::{Frame, GpuOptions, Overlay, Scene2D};
use glam::DVec3;
use std::path::Path;

fn target(msaa: bool) -> Offscreen {
    let t = Offscreen::new(GpuOptions { msaa }).expect("헤드리스 렌더에는 GPU 어댑터가 필요합니다");
    println!("{:?}, {}x", t.renderer.gpu.adapter.get_info().name, t.renderer.samples());
    t
}
fn luma([r, g, b, _]: [u8; 4]) -> i32 {
    (i32::from(r) * 3 + i32::from(g) * 6 + i32::from(b)) / 10
}
fn near(a: [u8; 4], hex: u32, tolerance: i32) -> bool {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8]
        .iter()
        .zip(a)
        .all(|(&x, y)| (i32::from(x) - i32::from(y)).abs() <= tolerance)
}
/// `center` 주변 정사각형에 조건을 만족하는 픽셀이 있는지.
fn any(image: &Image, center: Vec2, radius: i32, test: impl Fn([u8; 4]) -> bool) -> bool {
    let (cx, cy) = (center.x.round() as i32, center.y.round() as i32);
    (-radius..=radius).any(|dy| {
        (-radius..=radius).any(|dx| {
            let (x, y) = (cx + dx, cy + dy);
            x >= 0
                && y >= 0
                && x < image.width as i32
                && y < image.height as i32
                && test(image.pixel(x as u32, y as u32))
        })
    })
}
/// 가장 흔한 색(배경)이 아닌 픽셀의 비율.
fn coverage(image: &Image) -> f64 {
    let mut count = std::collections::HashMap::new();
    for p in image.rgba.chunks(4) {
        *count.entry([p[0], p[1], p[2]]).or_insert(0usize) += 1;
    }
    assert!(count.len() > 50, "색이 {}가지뿐인 빈 출력입니다", count.len());
    1.0 - *count.values().max().unwrap() as f64 / (image.rgba.len() / 4) as f64
}

fn check_2d(p: &Preview, image: &Image) {
    let at = |x, y| p.doc.camera.world_to_screen(Vec2::new(x, y), Preview::viewport());
    let covered = coverage(image);
    assert!((0.1..0.95).contains(&covered), "비어 있지 않은 픽셀 비율 {covered}");
    assert!(any(image, at(-110.0, 0.0), 2, |c| c[0] > 80 && c[0] > c[1] + 25), "X축");
    assert!(any(image, at(0.0, 68.0), 2, |c| c[1] > 70 && c[1] > c[0] + 20), "Y축");
    assert!(any(image, at(-80.0, 0.5), 2, |c| near(c, 0xDCEAFA, 12)), "외곽선");
    assert!(any(image, at(-53.0, 25.0), 2, |c| near(c, 0x71CEFF, 12)), "볼트 홀");
    assert!(any(image, at(-40.0, 61.0), 2, |c| c[1] > 120 && c[1] > c[0] + 60), "치수선");
    assert!(any(image, at(0.0, 61.0), 24, |c| near(c, 0x50E4CF, 25)), "치수 문자");
    assert!(any(image, at(0.0, 11.0), 3, |c| near(c, 0xFFF28C, 12)), "선택 강조");
    assert!(any(image, at(60.0, 25.0), 9, |c| near(c, 0xFFAB58, 12)), "스냅 마커");
    // 재질과 관통부의 채움이 다르다.
    let fill = |x, y| {
        let p = at(x, y);
        luma(image.pixel(p.x as u32, p.y as u32))
    };
    assert!(fill(43.3, -17.7) > fill(12.3, 5.3) + 15, "단면 채움");
}

fn check_3d(p: &Preview, image: &Image) {
    let cam: Camera3D = p.camera_3d();
    let at = |x, y, z| cam.project(DVec3::new(x, y, z), Preview::viewport()).unwrap();
    let pixel = |v: Vec2| image.pixel(v.x as u32, v.y as u32);
    assert!((0.1..0.95).contains(&coverage(image)));
    let top = luma(pixel(at(0.0, 30.0, 18.0)));
    // 카메라는 −Y·+X 쪽에 있으므로 슬롯의 +Y 내벽이 보인다.
    let wall = luma(pixel(at(0.0, 11.0, 12.0)));
    let front = luma(pixel(at(0.0, -45.0, 9.0)));
    let through = luma(pixel(at(-5.0, 8.0, 0.0)));
    assert!(top > wall + 15 && wall > through + 40, "윗면 {top}, 내벽 {wall}, 관통부 {through}");
    assert!(top > front + 15, "앞면 {front}");
    assert!(any(image, at(0.0, -45.0, 18.0), 2, |c| luma(c) > top + 20), "윗면 엣지");
    // 깊이 뒤로 숨은 아랫면 엣지가 윗면을 뚫고 보이면 안 된다.
    for x in [-50.0, -20.0, 20.0, 35.0] {
        let hidden = at(x, 45.0, 0.0);
        assert!(!any(image, hidden, 4, |c| (luma(c) - top).abs() > 4), "x={x} 엣지 누출");
    }
}

/// 표준 미리보기를 1x로 렌더해 저장소의 PNG를 갱신하고 내용을 검사한다.
#[test]
fn previews_are_written_and_not_blank() {
    let (mut t, p) = (target(false), Preview::default());
    assert_eq!(t.renderer.samples(), 1);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/renders");
    std::fs::create_dir_all(&dir).unwrap();
    let (plan, solid) = (p.render_2d(&mut t).unwrap(), p.render_3d(&mut t).unwrap());
    for (name, image) in [("preview_2d.png", &plan), ("preview_3d.png", &solid)] {
        assert_eq!((image.width, image.height), (WIDTH, HEIGHT));
        let path = dir.join(name);
        image::save_buffer(&path, &image.rgba, WIDTH, HEIGHT, image::ColorType::Rgba8).unwrap();
        let saved = image::open(&path).unwrap().into_rgba8();
        assert_eq!(saved.dimensions(), (WIDTH, HEIGHT));
        assert_eq!(saved.as_raw(), &image.rgba);
    }
    check_2d(&p, &plan);
    check_3d(&p, &solid);
}

#[test]
fn msaa_path_renders_same_scene() {
    let (mut t, p) = (target(true), Preview::default());
    if t.renderer.samples() == 1 {
        eprintln!("이 어댑터는 4x MSAA를 지원하지 않아 1x로 검사합니다");
    }
    check_2d(&p, &p.render_2d(&mut t).unwrap());
    check_3d(&p, &p.render_3d(&mut t).unwrap());
}

fn plan(t: &mut Offscreen, doc: &Document, camera: Camera2D, size: (u32, u32)) -> Image {
    let scene = Scene2D {
        doc,
        camera,
        selection: &[],
        overlay: &Overlay::default(),
        profile: None,
        show_grid: true,
        density: 1.0,
    };
    t.render(&Frame::Plan(scene), size.0, size.1).unwrap()
}

/// 선폭은 줌과 무관하게 화면 픽셀로 유지된다.
#[test]
fn line_width_is_constant_across_zoom() {
    let mut t = target(false);
    let mut ed = Editor::default();
    let line = Geometry::Line { a: Vec2::new(5.0, -1e4), b: Vec2::new(5.0, 1e4) };
    ed.execute(dodo_core::Command::Draw { layer: None, geometry: vec![line] }).unwrap();
    for scale in [0.5, 5.0, 500.0, 50_000.0] {
        let camera = Camera2D { center: Vec2::new(5.0, 3.0), px_per_mm: scale };
        let image = plan(&mut t, ed.doc(), camera, (201, 101));
        let bright = (0..201).filter(|&x| luma(image.pixel(x, 50)) > 150).count();
        assert!((2..=3).contains(&bright), "배율 {scale}에서 선폭 {bright}px");
    }
}

/// 크기를 바꿔 가며 렌더해도 첨부가 올바르게 다시 만들어지고 정렬 패딩이 제거된다.
#[test]
fn odd_sizes_and_empty_frames() {
    let mut t = target(true);
    for size in [(1, 1), (333, 77), (64, 200), (333, 77)] {
        let image = plan(&mut t, &Document::default(), Camera2D::default(), size);
        assert_eq!(image.rgba.len(), (size.0 * size.1 * 4) as usize);
    }
    let empty = t.render(&Frame::Empty, 50, 50).unwrap();
    assert!(empty.rgba.chunks(4).all(|p| near([p[0], p[1], p[2], p[3]], 0x0F141B, 1)));
}

/// 한글 문자는 시스템 글꼴로 그린다.
#[test]
fn korean_text_uses_system_font() {
    let mut t = target(false);
    let mut ed = Editor::default();
    let text = |content: &str| Geometry::Text {
        position: Vec2::new(-20.0, 0.0),
        height: 10.0,
        rotation: 0.0,
        content: content.into(),
    };
    let camera = Camera2D { center: Vec2::ZERO, px_per_mm: 4.0 };
    let mut images = vec![];
    for content in ["브래킷", "도면집"] {
        let id = ed.execute(dodo_core::Command::Draw { layer: None, geometry: vec![text(content)] }).unwrap()[0];
        images.push(plan(&mut t, ed.doc(), camera, (300, 200)).rgba);
        ed.execute(dodo_core::Command::Delete { ids: vec![id] }).unwrap();
    }
    assert_ne!(images[0], images[1], "빠진 글자 상자로만 그려졌습니다");
}

/// 다중행 문자는 줄마다 아래로 내려가고, 고스트·대칭축·기준점은 원본과 다른 색으로 겹친다.
#[test]
fn multiline_text_and_transform_overlay() {
    let mut t = target(false);
    let mut ed = Editor::default();
    let text = Geometry::Text { position: Vec2::ZERO, height: 5.0, rotation: 0.0, content: "HH\nHH".into() };
    ed.execute(dodo_core::Command::Draw { layer: None, geometry: vec![text] }).unwrap();
    let camera = Camera2D { center: Vec2::ZERO, px_per_mm: 8.0 };
    let image = plan(&mut t, ed.doc(), camera, (400, 300));
    let ink = |image: &Image, y0: u32, y1: u32| {
        (y0..y1).flat_map(|y| (202..260).map(move |x| (x, y))).filter(|&(x, y)| luma(image.pixel(x, y)) > 150).count()
    };
    // 높이 40px, 줄 간격 52px. 둘째 줄의 기준선은 y=202다.
    let (first, gap, second) = (ink(&image, 110, 150), ink(&image, 152, 160), ink(&image, 162, 202));
    assert!(first > 100 && second.abs_diff(first) < first / 4 && gap == 0, "{first} {gap} {second}");

    let overlay = Overlay {
        ghost: vec![Geometry::Line { a: Vec2::new(-20.0, 10.0), b: Vec2::new(-5.0, 10.0) }],
        base_point: Some(Vec2::new(-15.0, -10.0)),
        axis: Some((Vec2::new(-15.0, -10.0), Vec2::new(-15.0, 5.0))),
        ..Default::default()
    };
    let scene = Scene2D {
        doc: &Document::default(),
        camera,
        selection: &[],
        overlay: &overlay,
        profile: None,
        show_grid: false,
        density: 1.0,
    };
    let image = t.render(&Frame::Plan(scene), 400, 300).unwrap();
    assert!(any(&image, Vec2::new(80.0, 225.0), 6, |c| near(c, 0x50E4CF, 4)), "기준점");
    assert!(any(&image, Vec2::new(80.0, 160.0), 6, |c| near(c, 0x71CEFF, 12)), "대칭축");
    let ghost = image.pixel(100, 70);
    assert!(ghost[1] > 120 && !near(ghost, 0x50E4CF, 20), "고스트는 반투명하다: {ghost:?}");
}

/// 확대해도 격자선은 입력 간격에만 있고, 간격을 바꾸면 위치가 따라간다.
#[test]
fn grid_lines_match_snap_step() {
    let mut t = target(false);
    let mut doc = Document::default();
    let camera = Camera2D { center: Vec2::new(-30.0, 30.0), px_per_mm: 8.0 };
    for step in [5.0, 10.0, 25.0] {
        doc.set_grid_step(step).unwrap();
        let image = plan(&mut t, &doc, camera, (400, 300));
        // 가로 격자선을 피한 행에서 밝은 열이 간격의 배수와 정확히 일치한다.
        let y = (150.0 - (32.0 - 30.0) * 8.0) as u32;
        let lit = |x: f64| {
            let column = ((x + 30.0) * 8.0 + 200.0) as u32;
            (column - 1..=column).any(|c| luma(image.pixel(c, y)) > luma([0x0F, 0x14, 0x1B, 255]) + 4)
        };
        for x in -54..-6 {
            let x = f64::from(x);
            assert_eq!(lit(x), x % step == 0.0, "간격 {step}, x={x}");
        }
    }
}
