use dodo_core::extrude::{extrude_document, extrude_loops};
use dodo_core::*;
use std::f64::consts::{PI, TAU};

fn v(x: f64, y: f64) -> Vec2 {
    Vec2::new(x, y)
}
fn ring(points: &[(f64, f64)]) -> Vec<Seg> {
    (0..points.len())
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % points.len()]);
            Seg::line(v(a.0, a.1), v(b.0, b.1))
        })
        .collect()
}
fn square(cx: f64, cy: f64, h: f64) -> Vec<Seg> {
    ring(&[(cx - h, cy - h), (cx + h, cy - h), (cx + h, cy + h), (cx - h, cy + h)])
}
fn circle(x: f64, y: f64, r: f64) -> Vec<Seg> {
    vec![Seg::circle(v(x, y), r)]
}

#[test]
fn bracket_volume_and_watertight() {
    let doc = sample::bracket();
    let mesh = extrude_document(&doc, None).unwrap();
    let expected = sample::bracket_area() * 18.0;
    let error = (mesh.volume() - expected).abs() / expected;
    assert!(error < 0.005, "부피 오차 {error}");
    assert!(mesh.is_watertight());
    let (lo, hi) = mesh.bounds().unwrap();
    assert_eq!((lo.to_array(), hi.to_array()), ([-80.0, -45.0, 0.0], [80.0, 45.0, 18.0]));
    // 홀 벽의 법선은 홀 중심을 향한다.
    let inward = mesh
        .positions
        .iter()
        .zip(&mesh.normals)
        .filter(|(p, n)| n.z == 0.0 && (p.truncate().distance(v(60.0, 25.0)) - 7.0).abs() < 1e-9);
    let mut count = 0;
    for (p, n) in inward {
        assert!((v(60.0, 25.0) - p.truncate()).dot(n.truncate().as_dvec2()) > 6.9);
        count += 1;
    }
    assert!(count > 32);
    // 면 감김 방향과 저장된 법선이 일치한다.
    for (t, i) in mesh.triangles().zip(mesh.indices.chunks(3)) {
        let n = (t[1] - t[0]).cross(t[2] - t[0]);
        assert!(n.dot(mesh.normals[i[0] as usize].as_dvec3()) > 0.0);
    }
}

#[test]
fn stl_output_is_consistent() {
    let mesh = extrude_document(&sample::bracket(), None).unwrap();
    let count = mesh.indices.len() / 3;
    let bin = stl::to_binary(&mesh);
    assert_eq!(bin.len(), 84 + 50 * count);
    assert_eq!(u32::from_le_bytes(bin[80..84].try_into().unwrap()) as usize, count);
    assert!(!bin.starts_with(b"solid"));
    let mut volume = 0.0;
    for f in bin[84..].chunks(50) {
        let n: Vec<f64> = f[..48].chunks(4).map(|b| f64::from(f32::from_le_bytes(b.try_into().unwrap()))).collect();
        let p = |i: usize| glam::DVec3::new(n[i], n[i + 1], n[i + 2]);
        assert!((p(0).length() - 1.0).abs() < 1e-5);
        volume += p(3).dot(p(6).cross(p(9))) / 6.0;
    }
    assert!((volume - mesh.volume()).abs() / volume < 1e-4);
    let ascii = stl::to_ascii(&mesh, "Bracket 01");
    assert!(ascii.starts_with("solid Bracket_01\n") && ascii.ends_with("endsolid Bracket_01\n"));
    assert_eq!(ascii.matches("facet normal").count(), count);
}

#[test]
fn rejects_invalid_profiles() {
    let bad = |loops: Vec<Vec<Seg>>, h: f64| {
        assert!(matches!(extrude_loops(loops, h), Err(CadError::InvalidProfile(_))));
    };
    bad(vec![square(0.0, 0.0, 5.0)], 0.0);
    bad(vec![square(0.0, 0.0, 5.0)], -1.0);
    bad(vec![square(0.0, 0.0, 5.0)], f64::NAN);
    bad(vec![ring(&[(0.0, 0.0), (10.0, 10.0), (10.0, 0.0), (0.0, 9.0)])], 1.0); // 자기 교차
    bad(vec![square(0.0, 0.0, 5.0), square(5.0, 0.0, 5.0)], 1.0); // 상호 교차
    bad(vec![square(0.0, 0.0, 5.0), square(10.0, 0.0, 5.0)], 1.0); // 변 공유
    bad(vec![square(0.0, 0.0, 5.0), square(0.0, 0.0, 5.0)], 1.0); // 중복
    bad(vec![ring(&[(0.0, 0.0), (5.0, 0.0), (10.0, 0.0)])], 1.0); // 면적 없음
    bad(vec![ring(&[(0.0, 0.0), (10.0, 0.0), (4.0, 0.0), (4.0, 5.0)])], 1.0); // 되돌아 겹침
    bad(vec![square(0.0, 0.0, 5.0), circle(0.0, 0.0, 5.0)], 1.0); // 접촉
}

#[test]
fn chains_open_entities_and_reports_gaps() {
    let mut ed = Editor::default();
    let line = |a: (f64, f64), b: (f64, f64)| Geometry::Line { a: v(a.0, a.1), b: v(b.0, b.1) };
    // 방향과 순서가 섞인 선 3개와 반원 하나.
    let parts = vec![
        line((0.0, 0.0), (20.0, 0.0)),
        line((0.0, 10.0), (20.0, 10.0)),
        line((0.0, 10.0), (0.0, 0.0)),
        Geometry::Arc { center: v(20.0, 5.0), radius: 5.0, start: -PI / 2.0, sweep: PI },
    ];
    let ids = ed.execute(Command::Draw { layer: None, geometry: parts }).unwrap();
    let mesh = extrude_document(ed.doc(), None).unwrap();
    let expected = (200.0 + PI * 12.5) * 18.0;
    assert!((mesh.volume() - expected).abs() / expected < 0.005);
    ed.execute(Command::Delete { ids: vec![ids[2]] }).unwrap();
    let err = extrude_document(ed.doc(), None).unwrap_err();
    assert!(err.to_string().contains("열려"), "{err}");
}

#[test]
fn nested_islands_use_even_odd() {
    let loops = vec![square(0.0, 0.0, 10.0), square(0.0, 0.0, 6.0), square(0.0, 0.0, 2.0)];
    let mesh = extrude_loops(loops, 1.0).unwrap();
    assert!((mesh.volume() - (400.0 - 144.0 + 16.0)).abs() < 1e-6);
}

/// 결정적 난수로 다양한 별 모양 외곽과 구멍을 돌출해 수밀성을 확인한다.
#[test]
fn random_profiles_are_watertight() {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut rnd = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    for case in 0..400 {
        let n = 3 + (rnd() * 60.0) as usize;
        let size = 10f64.powf(rnd() * 5.0 - 1.0);
        let offset = v(rnd() - 0.5, rnd() - 0.5) * 2000.0;
        let star: Vec<(f64, f64)> = (0..n)
            .map(|i| {
                let p = offset + geom::unit(i as f64 / n as f64 * TAU) * size * (0.5 + 0.5 * rnd());
                (p.x, p.y)
            })
            .collect();
        let mut loops = vec![ring(&star)];
        // 외곽 내접 반경 안쪽에 겹치지 않는 원형 구멍을 배치한다.
        let safe = size * 0.5 * (PI / n as f64).cos() * 0.9;
        for k in 0..(rnd() * 6.0) as usize {
            let c = offset + geom::unit(k as f64 / 6.0 * TAU) * safe * 0.6;
            loops.push(circle(c.x, c.y, safe * (0.05 + 0.2 * rnd())));
        }
        let mesh = extrude_loops(loops, size).unwrap_or_else(|e| panic!("사례 {case} (n={n}, size={size}): {e}"));
        assert!(mesh.is_watertight());
    }
}

/// 격자형 볼트 홀처럼 y좌표가 정확히 일치하는 정점이 많은 단면.
#[test]
fn aligned_hole_grid_is_watertight() {
    let mut loops = vec![square(0.0, 0.0, 100.0)];
    for i in 0..9 {
        for j in 0..9 {
            let (x, y) = (f64::from(i) * 20.0 - 80.0, f64::from(j) * 20.0 - 80.0);
            loops.push(if (i + j) % 2 == 0 { circle(x, y, 6.0) } else { square(x, y, 5.0) });
        }
    }
    let mesh = extrude_loops(loops, 5.0).unwrap();
    let expected = (40000.0 - 41.0 * PI * 36.0 - 40.0 * 100.0) * 5.0;
    assert!((mesh.volume() - expected).abs() / expected < 0.005);
}
