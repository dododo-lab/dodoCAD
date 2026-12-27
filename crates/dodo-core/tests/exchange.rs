use dodo_core::*;

fn load_err(data: &[u8]) -> CadError {
    json_io::load(data).unwrap_err()
}

#[test]
fn json_roundtrip_is_exact() {
    let mut ed = Editor::new(sample::bracket());
    ed.execute(Command::Rotate { ids: vec![1, 2, 3], center: Vec2::new(0.1, 0.7), angle: 0.123456789 }).unwrap();
    ed.execute(Command::Delete { ids: vec![4] }).unwrap();
    let bytes = json_io::save(ed.doc()).unwrap();
    let back = json_io::load(&bytes).unwrap();
    assert!(back.same_content(ed.doc()));
    assert_eq!(back.camera, ed.doc().camera);
    assert_eq!(back.name, "Bracket_01");
    assert!(back.index_is_consistent());
    assert_eq!(json_io::save(&back).unwrap(), bytes);
    // 삭제된 ID를 재사용하지 않는다.
    let mut again = Editor::new(back);
    let max = again.doc().entities().last().unwrap().id;
    let id = again
        .execute(Command::Draw { layer: None, geometry: vec![Geometry::Circle { center: Vec2::ZERO, radius: 1.0 }] })
        .unwrap()[0];
    assert!(id > max);
}

#[test]
fn json_rejects_bad_input() {
    let good = String::from_utf8(json_io::save(&sample::bracket()).unwrap()).unwrap();
    assert!(matches!(
        load_err(good.replacen("\"version\": 1", "\"version\": 2", 1).as_bytes()),
        CadError::UnsupportedVersion(2)
    ));
    assert!(matches!(load_err(b"{}"), CadError::Json(_)));
    assert!(matches!(load_err(&good.as_bytes()[..good.len() / 2]), CadError::Json(_)));
    assert!(matches!(
        load_err(good.replacen("\"id\": 2,\n      \"layer\": 1", "\"id\": 1,\n      \"layer\": 1", 1).as_bytes()),
        CadError::Json(_)
    ));
    assert!(matches!(load_err(good.replacen("\"radius\": 7.0", "\"radius\": -7.0", 1).as_bytes()), CadError::Json(_)));
    assert!(matches!(load_err(good.replacen("\"layer\": 2", "\"layer\": 99", 1).as_bytes()), CadError::Json(_)));
}

#[test]
fn dxf_roundtrip_preserves_geometry_and_layers() {
    let doc = sample::bracket();
    let (bytes, warnings) = dxf_io::export(&doc).unwrap();
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let (back, warnings) = dxf_io::import(&bytes, "재열기").unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let layers = |d: &Document| {
        d.layers()
            .iter()
            .map(|l| (l.name.clone(), l.color, l.visible, l.locked, l.line_type, l.extrudable))
            .collect::<Vec<_>>()
    };
    assert_eq!(layers(&back), layers(&doc));
    let shapes = |d: &Document| {
        d.entities()
            .filter(|e| d.layer(e.layer).unwrap().name != "치수")
            .map(|e| (d.layer(e.layer).unwrap().name.clone(), e.construction, e.geometry.clone()))
            .collect::<Vec<_>>()
    };
    let (a, b) = (shapes(&doc), shapes(&back));
    assert_eq!(a.len(), b.len());
    for ((la, ca, ga), (lb, cb, gb)) in a.iter().zip(&b) {
        assert_eq!((la, ca), (lb, cb));
        for (s, t) in ga.segments().iter().zip(gb.segments()) {
            for k in 0..=4 {
                let k = f64::from(k) / 4.0;
                assert!(s.point_at(k).distance(t.point_at(k)) <= 1e-6);
            }
        }
    }
    // 치수는 문자로 남는다.
    let texts: Vec<_> = back
        .entities()
        .filter_map(|e| match &e.geometry {
            Geometry::Text { content, .. } => Some(content.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["160.00", "90.00", "120.00", "4×Ø14"]);
    // 다시 연 도면도 같은 부피로 돌출된다.
    let v = |d: &Document| extrude::extrude_document(d, None).unwrap().volume();
    assert!((v(&doc) - v(&back)).abs() < 1e-3);
}

fn dxf(entities: &str, units: i32) -> Vec<u8> {
    format!(
        "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$INSUNITS\n70\n{units}\n0\nENDSEC\n\
         0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n"
    )
    .into_bytes()
}

#[test]
fn dxf_units_warnings_and_mirrored_normals() {
    let body = "0\nLINE\n8\nA\n10\n0\n20\n0\n30\n0\n11\n1\n21\n2\n31\n0\n\
                0\nLINE\n8\nA\n10\n5\n20\n5\n30\n0\n11\n5\n21\n5\n31\n0\n\
                0\nRAY\n8\nA\n10\n0\n20\n0\n30\n0\n11\n1\n21\n0\n31\n0\n\
                0\nCIRCLE\n8\nB\n10\n3\n20\n1\n30\n7\n40\n2\n210\n0\n220\n0\n230\n-1\n";
    let (doc, warnings) = dxf_io::import(&dxf(body, 1), "inch").unwrap();
    let g: Vec<_> = doc.entities().map(|e| e.geometry.clone()).collect();
    assert_eq!(g[0], Geometry::Line { a: Vec2::ZERO, b: Vec2::new(25.4, 50.8) });
    let Geometry::Circle { center, radius } = g[1] else { panic!("{g:?}") };
    assert!(center.distance(Vec2::new(-76.2, 25.4)) < 1e-9 && (radius - 50.8).abs() < 1e-9);
    assert_eq!(g.len(), 2);
    assert_eq!(warnings.len(), 3, "{warnings:?}");
    assert!(warnings[0].contains("RAY 1개"));
    assert!(
        !dxf_io::import(&dxf(body, 0), "").unwrap().1.iter().any(|w| w.contains("단위")),
        "Unitless(0)는 경고 없이 mm로 읽는다"
    );
}

/// 여러 줄 문자와 그리드 간격은 문서 형식에 그대로 남고, 간격이 없는 이전 문서는 기본값으로 읽는다.
#[test]
fn json_keeps_multiline_text_and_grid_step() {
    let mut ed = Editor::default();
    let text = Geometry::Text {
        position: Vec2::new(12.5, -8.0),
        height: 7.0,
        rotation: 90f64.to_radians(),
        content: "첫째 줄\n둘째 줄".into(),
    };
    ed.execute(Command::Draw { layer: None, geometry: vec![text.clone()] }).unwrap();
    assert!(ed.set_grid_step(25.0).unwrap());
    let bytes = json_io::save(ed.doc()).unwrap();
    let back = json_io::load(&bytes).unwrap();
    assert_eq!(back.entities().next().unwrap().geometry, text);
    assert_eq!(back.grid_step_mm(), 25.0);
    let json = String::from_utf8(bytes).unwrap();
    let old = json.replace("  \"gridStepMm\": 25.0,\n", "");
    assert_ne!(old, json);
    assert_eq!(json_io::load(old.as_bytes()).unwrap().grid_step_mm(), 10.0);
    assert!(matches!(load_err(json.replace("25.0", "-1.0").as_bytes()), CadError::Json(_)));

    // DXF에는 줄마다 나눠 쓰고 위치와 각도를 지킨다.
    let (dxf, warnings) = dxf_io::export(ed.doc()).unwrap();
    assert!(warnings[0].contains("여러 줄 문자 1개"));
    let (doc, _) = dxf_io::import(&dxf, "").unwrap();
    let lines: Vec<_> = doc.entities().map(|e| e.geometry.clone()).collect();
    let Geometry::Text { position, content, .. } = &lines[1] else { panic!("{lines:?}") };
    assert_eq!((lines.len(), content.as_str()), (2, "둘째 줄"));
    assert!(position.distance(Vec2::new(12.5 + 1.3 * 7.0, -8.0)) < 1e-9);
}

#[test]
fn dxf_rejects_garbage() {
    for bad in [&b""[..], b"not a dxf", b"\0\xff\xfe\x80 binary", b"0\nSECTION\n2\nENTITIES\n0\nLINE\n10\nabc\n"] {
        assert!(matches!(dxf_io::import(bad, "x"), Err(CadError::Dxf(_))), "{bad:?}");
    }
}
