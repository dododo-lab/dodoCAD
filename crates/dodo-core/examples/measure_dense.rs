//! 밀집 도면에서 자주 부르는 연산의 시간을 잰다. 정확성은 `tests/dense.rs`가 검사한다.
//!
//! `cargo run --release -p dodo-core --example measure_dense`

use dodo_core::pdf_io::{PdfOptions, PdfScope, export_with_options};
use dodo_core::*;
use std::hint::black_box;
use std::time::Instant;

fn v(x: f64, y: f64) -> Vec2 {
    Vec2::new(x, y)
}

/// 준비 실행 뒤 `rounds`번 재서 중앙값과 95백분위(µs)를 적는다. 한 번에 `inner`회 반복한 평균이다.
fn measure(name: &str, rounds: usize, inner: usize, mut run: impl FnMut(usize)) {
    (0..rounds / 5 + 1).for_each(&mut run);
    let mut times: Vec<f64> = (0..rounds)
        .map(|i| {
            let start = Instant::now();
            (0..inner).for_each(|j| run(i * inner + j));
            start.elapsed().as_secs_f64() * 1e6 / inner as f64
        })
        .collect();
    times.sort_by(f64::total_cmp);
    println!("{name:<28} 중앙값 {:>10.3} µs   p95 {:>10.3} µs", times[rounds / 2], times[rounds * 95 / 100]);
}

fn main() {
    let mut ed = Editor::new(Document::new("측정"));
    for i in 0..60 {
        ed.add_layer(&format!("추가 {i}"), "#FFFFFF").expect("새 이름");
    }
    // 8,000개의 선과 원. 마지막에 만든 활성 레이어에 그린다.
    let shapes = (0..8_000).map(|i| {
        let p = v(f64::from(i % 100) * 4.0, f64::from(i / 100) * 4.0);
        if i % 4 == 0 {
            Geometry::Circle { center: p, radius: 2.5 }
        } else {
            Geometry::Line { a: p, b: p + v(5.0, f64::from(i % 7) - 3.0) }
        }
    });
    ed.execute(Command::Draw { layer: None, geometry: shapes.collect() }).expect("유효한 형상");
    // 한 점 둘레에 600개의 조각이 모인 곳.
    let hub = v(-200.0, -200.0);
    let spokes = (0..600).map(|i| {
        let u = geom::unit(f64::from(i) * 0.0104);
        Geometry::Line { a: hub + u, b: hub + u * 1.3 }
    });
    ed.execute(Command::Draw { layer: None, geometry: spokes.collect() }).expect("유효한 형상");
    let doc = ed.doc();
    let cursor = |i: usize| v((i * 37 % 397) as f64, (i * 53 % 317) as f64);
    let snaps = SnapSettings::default();
    let snap = |at: Vec2, px_per_mm: f64| {
        let q = SnapQuery { cursor: at, reference: None, px_per_mm, enter_px: 14.0, exit_px: 20.0, previous: None };
        black_box(doc.snap(&snaps, &q));
    };
    measure("query (반경 10mm)", 500, 20, |i| {
        black_box(doc.query(Aabb::around(cursor(i), 10.0)));
    });
    measure("snap (일반)", 500, 5, |i| snap(cursor(i), 10.0));
    measure("snap (축소, 조각 다수)", 100, 1, |i| snap(cursor(i), 1.0));
    measure("snap (조각 600개)", 100, 1, |_| snap(hub, 10.0));
    measure("표시 여부 전체 조회", 200, 1, |_| {
        black_box(doc.entities().filter(|e| doc.is_visible(e)).count());
    });
    let region = Aabb { min: v(100.0, 100.0), max: v(130.0, 120.0) };
    let options = PdfOptions { scope: PdfScope::Region(region), ..PdfOptions::default() };
    measure("영역 PDF", 100, 1, |_| {
        black_box(export_with_options(doc, &options).expect("유효한 영역"));
    });
    let mut text = Editor::default();
    let content = "한글 도면 부품 번호 재질 두께 표면 처리".to_string();
    let g = Geometry::Text { position: Vec2::ZERO, height: 5.0, rotation: 0.0, content };
    text.execute(Command::Draw { layer: None, geometry: vec![g] }).expect("유효한 문자");
    measure("한글 PDF", 50, 1, |_| {
        black_box(pdf_io::export(text.doc()).expect("유효한 도면"));
    });
}
