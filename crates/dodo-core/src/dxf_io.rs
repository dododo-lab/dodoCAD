//! DXF 입출력. LINE/CIRCLE/ARC/LWPOLYLINE/POLYLINE/TEXT, 레이어, 단위를 지원한다.
//! 가져올 때는 INSERT(블록 전개), MTEXT, ELLIPSE, SPLINE, HATCH(경계)도 읽는다.
//! 옮기지 못한 항목은 경고 목록으로 돌려준다.

pub(crate) mod curve;
pub(crate) mod hatch;
pub(crate) mod mtext;
mod source;

use crate::document::{LineType, default_layers, parse_hex};
use crate::entity::{TEXT_LINE_SPACING, text_descent, text_width};
use crate::{CadError, DimensionKind, Document, Entity, Geometry, Layer, PolyVertex, Result, Vec2, geom};
use dxf::entities::{self as dx, EntityType};
use dxf::enums::{AcadVersion, AttachmentPoint, Units};
use dxf::{Block, Color, Drawing, LwPolylineVertex, Point, Vector, XData, XDataItem};
use glam::DAffine2;
use hatch::Hatch;
use std::collections::{BTreeMap, HashMap};

const APP: &str = "DODOCAD";
/// 치수를 문자로 풀어 쓸 때의 글자 높이(mm).
const DIM_TEXT_HEIGHT: f64 = 3.5;
/// 도면에 직접 놓인 INSERT를 1로 센 블록 중첩 한도.
const MAX_BLOCK_DEPTH: usize = 8;
/// 블록 전개로 처리할 작업량의 상한. 작은 파일이 기하급수적으로 불어나 메모리를 소진하지 못하게 한다.
const MAX_BLOCK_WORK: usize = 1_000_000;

fn xdata(items: impl IntoIterator<Item = String>) -> XData {
    XData { application_name: APP.into(), items: items.into_iter().map(XDataItem::Str).collect() }
}

fn tags(data: &[XData]) -> HashMap<&str, &str> {
    data.iter()
        .filter(|x| x.application_name == APP)
        .flat_map(|x| &x.items)
        .filter_map(|i| match i {
            XDataItem::Str(s) => s.split_once('='),
            _ => None,
        })
        .collect()
}

/// AutoCAD 색 번호(ACI)의 근사 RGB.
pub(crate) fn aci_rgb(index: u8) -> [u8; 3] {
    match index {
        1 => [255, 0, 0],
        2 => [255, 255, 0],
        3 => [0, 255, 0],
        4 => [0, 255, 255],
        5 => [0, 0, 255],
        6 => [255, 0, 255],
        8 => [128; 3],
        9 => [192; 3],
        10..=249 => {
            let hue = f64::from(index / 10 - 1) * 0.25; // 15°를 60° 단위로 나눈 값
            let value = [255.0, 165.0, 127.0, 76.0, 38.0][usize::from(index % 10 / 2)];
            let low = if index % 2 == 1 { 0.5 } else { 0.0 };
            [5.0, 3.0, 1.0].map(|n: f64| {
                let k = (n + hue) % 6.0;
                let t = k.min(4.0 - k).clamp(0.0, 1.0);
                (value * (1.0 - (1.0 - low) * t)).round() as u8
            })
        }
        250..=255 => [51 + (index - 250) * 40; 3],
        _ => [255; 3],
    }
}

fn nearest_aci(rgb: [u8; 3]) -> u8 {
    let score =
        |i: &u8| -> i32 { aci_rgb(*i).iter().zip(rgb).map(|(&a, b)| (i32::from(a) - i32::from(b)).pow(2)).sum() };
    (1..=255).min_by_key(score).unwrap_or(7)
}

fn line_type_name(t: LineType) -> &'static str {
    match t {
        LineType::Continuous => "CONTINUOUS",
        LineType::Center => "CENTER",
        LineType::Hidden => "HIDDEN",
    }
}

fn point(p: Vec2) -> Point {
    Point::new(p.x, p.y, 0.0)
}

fn entity_types(g: &Geometry) -> Vec<EntityType> {
    let line = |a: Vec2, b: Vec2| EntityType::Line(dx::Line::new(point(a), point(b)));
    let text = |at: Vec2, height: f64, rotation: f64, value: &str| {
        EntityType::Text(dx::Text {
            location: point(at),
            text_height: height,
            rotation: rotation.to_degrees(),
            value: value.replace(['\r', '\n'], " "),
            ..Default::default()
        })
    };
    match g {
        Geometry::Line { a, b } => vec![line(*a, *b)],
        Geometry::Circle { center, radius } => {
            vec![EntityType::Circle(dx::Circle::new(point(*center), *radius))]
        }
        Geometry::Arc { center, radius, start, sweep } => {
            let deg = |a: f64| geom::norm_angle(a).to_degrees();
            vec![EntityType::Arc(dx::Arc::new(point(*center), *radius, deg(*start), deg(start + sweep)))]
        }
        Geometry::Polyline { vertices, closed } => {
            let mut p = dx::LwPolyline {
                vertices: vertices
                    .iter()
                    .map(|v| LwPolylineVertex { x: v.point.x, y: v.point.y, bulge: v.bulge, ..Default::default() })
                    .collect(),
                ..Default::default()
            };
            p.set_is_closed(*closed);
            vec![EntityType::LwPolyline(p)]
        }
        Geometry::Rectangle { .. } => entity_types(&Geometry::from_path(&g.segments(), true)),
        Geometry::Text { position, height, rotation, content } => {
            // dxf 크레이트의 MTEXT 출력은 회전을 0으로 덮어쓰므로 줄마다 TEXT로 쓴다.
            let down = -geom::left(geom::unit(*rotation)) * *height * TEXT_LINE_SPACING;
            let lines = content.split('\n').enumerate().filter(|(_, l)| !l.trim().is_empty());
            lines.map(|(i, l)| text(*position + down * i as f64, *height, *rotation, l)).collect()
        }
        Geometry::Dimension { dimension, .. } => {
            let mut out: Vec<_> = g.segments().iter().flat_map(|s| entity_types(&Geometry::from_seg(s))).collect();
            let label = g.dimension_label().unwrap_or_default();
            if !label.is_empty() {
                let (at, rotation) = match *dimension {
                    DimensionKind::Linear { a, b, offset } => {
                        let n = geom::left((b - a).normalize());
                        ((a + b) * 0.5 + n * (offset + 1.0), (b - a).to_angle())
                    }
                    DimensionKind::Radius { edge, .. } => (edge, 0.0),
                    DimensionKind::Angular { vertex, radius, start, sweep } => {
                        (vertex + geom::unit(start + sweep * 0.5) * (radius + 1.0), 0.0)
                    }
                    DimensionKind::Leader { elbow, .. } => (elbow, 0.0),
                };
                out.push(text(at, DIM_TEXT_HEIGHT, rotation, &label));
            }
            out
        }
    }
}

/// R2010 ASCII DXF로 내보낸다. 두 번째 값은 형식상 잃는 정보의 목록이다.
pub fn export(doc: &Document) -> Result<(Vec<u8>, Vec<String>)> {
    let mut drawing = Drawing::new();
    drawing.header.version = AcadVersion::R2010;
    drawing.header.default_drawing_units = Units::Millimeters;
    drawing.add_app_id(dxf::tables::AppId { name: APP.into(), ..Default::default() });
    for t in [LineType::Center, LineType::Hidden] {
        let pattern: &[f64] = match t {
            LineType::Center => &[12.0, -4.0, 2.0, -4.0],
            _ => &[6.0, -4.0],
        };
        drawing.add_line_type(dxf::tables::LineType {
            name: line_type_name(t).into(),
            element_count: pattern.len() as i32,
            total_pattern_length: pattern.iter().map(|v| v.abs()).sum(),
            dash_dot_space_lengths: pattern.to_vec(),
            ..Default::default()
        });
    }
    let mut names: HashMap<u64, String> = HashMap::new();
    for l in doc.layers() {
        // DXF 레이어 이름은 고유해야 하고 일부 문자를 쓸 수 없다.
        let mut name: String =
            l.name.chars().map(|c| if c.is_control() || "<>/\\\":;?*|=`".contains(c) { '_' } else { c }).collect();
        if name.trim().is_empty() || names.values().any(|n| n.eq_ignore_ascii_case(&name)) {
            name = format!("{name}_{}", l.id);
        }
        drawing.add_layer(dxf::tables::Layer {
            name: name.clone(),
            color: Color::from_index(nearest_aci(l.color)),
            line_type_name: line_type_name(l.line_type).into(),
            is_layer_on: l.visible,
            x_data: vec![xdata([
                format!("color={}", l.color_hex()),
                format!("locked={}", l.locked),
                format!("extrudable={}", l.extrudable),
            ])],
            ..Default::default()
        });
        names.insert(l.id, name);
    }
    let (mut dimensions, mut multiline) = (0, 0);
    for e in doc.entities() {
        multiline += usize::from(matches!(&e.geometry, Geometry::Text { content, .. } if content.contains('\n')));
        dimensions += usize::from(matches!(e.geometry, Geometry::Dimension { .. }));
        for t in entity_types(&e.geometry) {
            let mut d = dx::Entity::new(t);
            d.common.layer = names.get(&e.layer).cloned().unwrap_or_else(|| "0".into());
            if e.construction {
                d.common.x_data.push(xdata(["construction=true".to_string()]));
            }
            drawing.add_entity(d);
        }
    }
    let mut out = vec![];
    drawing.save(&mut out).map_err(|e| CadError::Dxf(e.to_string()))?;
    let mut warnings = vec![];
    if dimensions > 0 {
        warnings.push(format!("치수 {dimensions}개를 선과 문자로 분해했습니다"));
    }
    if multiline > 0 {
        warnings.push(format!("여러 줄 문자 {multiline}개를 줄마다 나눴습니다"));
    }
    Ok((out, warnings))
}

/// DXF를 새 문서로 읽는다. 실패하면 호출자의 문서에는 아무 영향이 없다.
pub fn import(data: &[u8], name: &str) -> Result<(Document, Vec<String>)> {
    if data.len() > crate::json_io::MAX_INPUT_BYTES {
        return Err(CadError::Dxf("파일이 너무 큽니다".into()));
    }
    // 빈 입력이나 임의의 바이트도 빈 도면으로 읽히는 경우가 있어 구조를 먼저 확인한다.
    let binary = data.starts_with(b"AutoCAD Binary DXF");
    if !binary && !data.windows(7).any(|w| w == b"SECTION") {
        return Err(CadError::Dxf("DXF 구조를 찾을 수 없습니다".into()));
    }
    let source = if binary { source::Source { data: data.into(), hatches: vec![] } } else { source::prepare(data) };
    let mut reader = std::io::Cursor::new(source.data.as_ref());
    let drawing = Drawing::load(&mut reader).map_err(|e| CadError::Dxf(e.to_string()))?;

    let mut warnings = vec![];
    if binary && data.windows(6).any(|w| w == b"HATCH\0") {
        warnings.push("바이너리 DXF의 HATCH는 읽을 수 없어 건너뛰었습니다".into());
    }
    let scale = unit_scale(drawing.header.default_drawing_units).unwrap_or_else(|| {
        if drawing.header.default_drawing_units != Units::Unitless {
            warnings.push(format!("지원하지 않는 단위 {:?}를 mm로 읽었습니다", drawing.header.default_drawing_units));
        }
        1.0
    });

    let defaults = default_layers();
    let mut layers: Vec<Layer> = vec![];
    let mut by_name: HashMap<String, u64> = HashMap::new();
    let used: std::collections::HashSet<String> = drawing.entities().map(|e| e.common.layer.to_lowercase()).collect();
    for l in drawing.layers() {
        let key = l.name.to_lowercase();
        if by_name.contains_key(&key) || (l.name == "0" && !used.contains("0")) {
            continue;
        }
        let tags = tags(&l.x_data);
        let known = defaults.iter().find(|d| d.name == l.name);
        let line_type = crate::dwg_io::line_type(&l.line_type_name).0;
        let id = layers.len() as u64 + 1;
        by_name.insert(key, id);
        layers.push(Layer {
            id,
            name: l.name.clone(),
            color: tags
                .get("color")
                .and_then(|c| parse_hex(c))
                .unwrap_or_else(|| aci_rgb(l.color.index().unwrap_or(7))),
            visible: l.is_layer_on,
            locked: tags.get("locked") == Some(&"true"),
            line_type,
            extrudable: match tags.get("extrudable") {
                Some(v) => *v == "true",
                None => known.map_or(line_type == LineType::Continuous, |d| d.extrudable),
            },
        });
    }

    let mut importer = Importer {
        blocks: drawing.blocks().map(|b| (b.name.to_lowercase(), b)).collect(),
        hatches: &source.hatches,
        layers,
        by_name,
        entities: vec![],
        skipped: BTreeMap::new(),
        notes: BTreeMap::new(),
        elevated: 0,
        invalid: 0,
        work: 0,
        path: vec![],
    };
    let units = DAffine2::from_scale(Vec2::splat(scale));
    for e in drawing.entities() {
        importer.add(e, &units, None);
    }
    let Importer { mut layers, entities, skipped, notes, elevated, invalid, .. } = importer;
    for (name, count) in skipped {
        warnings.push(format!("지원하지 않는 {name} {count}개를 건너뛰었습니다"));
    }
    warnings.extend(notes.into_iter().map(|(note, count)| format!("{note} ({count}건)")));
    if invalid > 0 {
        warnings.push(format!("크기가 0이거나 유효하지 않은 형상 {invalid}개를 건너뛰었습니다"));
    }
    if elevated > 0 {
        warnings.push(format!("Z 좌표가 있는 형상 {elevated}개를 XY 평면에 투영했습니다"));
    }
    if layers.is_empty() {
        layers = defaults;
    }
    let active = layers.iter().find(|l| l.visible && !l.locked).map(|l| l.id);
    let next = entities.len() as u64 + 1;
    let mut doc = Document::from_parts(name.into(), Default::default(), layers, active, 18.0, next, entities)
        .map_err(|e| CadError::Dxf(e.to_string()))?;
    doc.camera = doc.fit_camera(Vec2::new(1080.0, 1080.0), 80.0);
    Ok((doc, warnings))
}

fn unit_scale(u: Units) -> Option<f64> {
    Some(match u {
        Units::Millimeters => 1.0,
        Units::Inches => 25.4,
        Units::Feet => 304.8,
        Units::Yards => 914.4,
        Units::Mils => 0.0254,
        Units::Microns => 1e-3,
        Units::Centimeters => 10.0,
        Units::Decimeters => 100.0,
        Units::Meters => 1e3,
        Units::Kilometers => 1e6,
        _ => return None,
    })
}

fn xy(p: &Point) -> Vec2 {
    Vec2::new(p.x, p.y)
}

/// 법선이 −Z인 객체 좌표계(OCS)는 X축이 뒤집혀 있다.
fn from_ocs(normal_z: f64) -> DAffine2 {
    DAffine2::from_scale(Vec2::new(if normal_z < 0.0 { -1.0 } else { 1.0 }, 1.0))
}

/// 엔티티를 월드 mm 형상으로 바꾸며 레이어와 경고를 모은다.
struct Importer<'a> {
    blocks: HashMap<String, &'a Block>,
    hatches: &'a [Option<Hatch>],
    layers: Vec<Layer>,
    by_name: HashMap<String, u64>,
    entities: Vec<Entity>,
    skipped: BTreeMap<String, usize>,
    /// 일부만 옮긴 항목의 사유와 횟수.
    notes: BTreeMap<String, usize>,
    elevated: usize,
    invalid: usize,
    /// 블록 전개로 처리한 작업량.
    work: usize,
    /// 전개 중인 블록 이름. 길이가 현재 깊이다.
    path: Vec<String>,
}

impl<'a> Importer<'a> {
    fn note(&mut self, text: impl Into<String>) {
        *self.notes.entry(text.into()).or_default() += 1;
    }

    fn layer(&mut self, name: &str) -> u64 {
        let layers = &mut self.layers;
        *self.by_name.entry(name.to_lowercase()).or_insert_with(|| {
            let id = layers.len() as u64 + 1;
            layers.push(Layer {
                id,
                name: name.into(),
                color: [255; 3],
                visible: true,
                locked: false,
                line_type: LineType::Continuous,
                extrudable: true,
            });
            id
        })
    }

    /// `m`은 엔티티가 놓인 좌표계에서 월드 mm로 가는 변환, `inherited`는 블록 안 "0" 레이어가 따를 레이어다.
    fn add(&mut self, e: &'a dx::Entity, m: &DAffine2, inherited: Option<&str>) {
        let layer = match inherited {
            Some(parent) if e.common.layer == "0" => parent,
            _ => &e.common.layer,
        };
        let construction = tags(&e.common.x_data).get("construction") == Some(&"true");
        let push = |importer: &mut Self, g: Geometry, z: f64, construction: bool| {
            if g.validate().is_err() {
                importer.invalid += 1;
                return;
            }
            importer.elevated += usize::from(z.abs() > 1e-9);
            if let Geometry::Polyline { vertices, .. } = &g {
                importer.work += if importer.path.is_empty() { 0 } else { vertices.len() / 8 };
            }
            let layer = importer.layer(layer);
            let id = importer.entities.len() as u64 + 1;
            importer.entities.push(Entity { id, layer, construction, geometry: g });
        };
        match &e.specific {
            EntityType::Insert(i) => self.insert(i, m, layer),
            // 블록 안의 속성 정의는 틀일 뿐 도면에 보이지 않는다.
            EntityType::AttributeDefinition(_) if !self.path.is_empty() => {}
            EntityType::Shape(s) if s.name == source::HATCH_MARKER => {
                let Some(Some(hatch)) = self.hatches.get(s.size as usize) else {
                    self.note("HATCH의 경계를 해석할 수 없어 건너뛰었습니다");
                    return;
                };
                let (contours, broken) = hatch.contours(&(*m * from_ocs(hatch.normal_z)));
                for g in contours {
                    // 해치 경계는 대개 이미 있는 윤곽과 겹치므로 자동 돌출 단면에서는 뺀다.
                    push(self, g, hatch.elevation, true);
                }
                if broken > 0 {
                    self.note("HATCH 경계 일부를 이을 수 없어 열린 윤곽으로 남기거나 뺐습니다");
                }
            }
            EntityType::Spline(s) => match self.spline(s, m) {
                Some(g) => push(self, g, max_z(s.control_points.iter().chain(&s.fit_points)), construction),
                None => self.note("SPLINE의 유효한 점이 부족해 건너뛰었습니다"),
            },
            other => match convert(other) {
                Some(c) => {
                    let g = match c.shape {
                        Shape::Geometry(g) => curve::transform(&g, &(*m * from_ocs(c.normal_z))),
                        Shape::Ellipse { center, major, minor, start, sweep } => {
                            curve::from_points(curve::ellipse(center, major, minor, start, sweep, m))
                        }
                    };
                    push(self, g, c.z, construction);
                }
                None => *self.skipped.entry(type_name(other)).or_default() += 1,
            },
        }
    }

    fn insert(&mut self, i: &'a dx::Insert, m: &DAffine2, layer: &str) {
        let key = i.name.to_lowercase();
        let Some(&block) = self.blocks.get(&key) else {
            return self.note(format!("INSERT '{}': 블록 정의가 없어 건너뛰었습니다", i.name));
        };
        if self.path.contains(&key) {
            return self.note(format!("INSERT '{}': 순환 참조를 건너뛰었습니다", i.name));
        }
        if self.path.len() >= MAX_BLOCK_DEPTH {
            return self.note(format!("INSERT '{}': 중첩이 {MAX_BLOCK_DEPTH}단계를 넘어 건너뛰었습니다", i.name));
        }
        if block.is_xref() && block.entities.is_empty() {
            return self.note(format!("INSERT '{}': 외부 참조 파일을 읽을 수 없어 건너뛰었습니다", i.name));
        }
        if i.attributes().next().is_some() {
            self.note(format!("INSERT '{}': 블록 속성 문자를 건너뛰었습니다", i.name));
        }
        // 배열 간격은 축척과 무관하고 회전만 따른다.
        let placed = *m
            * from_ocs(i.extrusion_direction.z)
            * DAffine2::from_angle_translation(i.rotation.to_radians(), xy(&i.location));
        let local = DAffine2::from_scale(Vec2::new(i.x_scale_factor, i.y_scale_factor))
            * DAffine2::from_translation(-xy(&block.base_point));
        self.elevated += usize::from(i.location.z.abs() > 1e-9);
        self.path.push(key);
        let cells = (0..i.row_count.max(1)).flat_map(|r| (0..i.column_count.max(1)).map(move |c| (r, c)));
        'array: for (row, column) in cells {
            let cell = Vec2::new(f64::from(column) * i.column_spacing, f64::from(row) * i.row_spacing);
            let m = placed * DAffine2::from_translation(cell) * local;
            // 빈 블록의 거대한 배열도 끝나도록 칸마다 한 번은 센다.
            for e in std::iter::once(None).chain(block.entities.iter().map(Some)) {
                if self.work >= MAX_BLOCK_WORK {
                    self.note("블록을 펼친 결과가 너무 커서 나머지를 생략했습니다");
                    break 'array;
                }
                self.work += 1;
                if let Some(e) = e {
                    self.add(e, &m, Some(layer));
                }
            }
        }
        self.path.pop();
    }

    fn spline(&mut self, s: &dx::Spline, m: &DAffine2) -> Option<Geometry> {
        let curve = curve::Spline {
            degree: usize::try_from(s.degree_of_curve).unwrap_or(0),
            knots: s.knot_values.clone(),
            control: s.control_points.iter().map(xy).collect(),
            weights: s.weight_values.clone(),
        };
        if let Some(points) = curve.flatten(m) {
            return Some(curve::from_points(points));
        }
        // 맞춤점만 저장한 파일도 있으므로 제어점이 모자라면 맞춤점을 잇는다.
        for (points, name) in [(&s.control_points, "제어점"), (&s.fit_points, "맞춤점")] {
            let points = points.iter().map(xy).filter(|p| p.is_finite()).map(|p| m.transform_point2(p)).collect();
            let g = curve::from_points(points);
            if g.validate().is_ok() {
                self.note(format!("SPLINE의 차수·매듭·가중치가 유효하지 않아 {name}을 이은 폴리선으로 바꿨습니다"));
                return Some(g);
            }
        }
        None
    }
}

fn max_z<'p>(points: impl IntoIterator<Item = &'p Point>) -> f64 {
    points.into_iter().map(|p| p.z.abs()).fold(0.0, f64::max)
}

enum Shape {
    Geometry(Geometry),
    /// 근사 오차를 월드 mm에서 재도록 변환을 적용하기 전까지 식으로 둔다.
    Ellipse {
        center: Vec2,
        major: Vec2,
        minor: Vec2,
        start: f64,
        sweep: f64,
    },
}

struct Converted {
    shape: Shape,
    /// 객체 좌표계로 저장된 유형의 법선. 월드 좌표로 저장된 유형은 1이다.
    normal_z: f64,
    z: f64,
}

fn convert(e: &EntityType) -> Option<Converted> {
    let done = |g, normal_z, z| Some(Converted { shape: Shape::Geometry(g), normal_z, z });
    match e {
        EntityType::Line(l) => done(Geometry::Line { a: xy(&l.p1), b: xy(&l.p2) }, 1.0, l.p1.z.abs().max(l.p2.z.abs())),
        EntityType::Circle(c) => {
            done(Geometry::Circle { center: xy(&c.center), radius: c.radius }, c.normal.z, c.center.z)
        }
        EntityType::Arc(a) => {
            let start = a.start_angle.to_radians();
            let sweep = geom::norm_angle(a.end_angle.to_radians() - start);
            let sweep = if sweep < 1e-9 { std::f64::consts::TAU } else { sweep };
            done(Geometry::Arc { center: xy(&a.center), radius: a.radius, start, sweep }, a.normal.z, a.center.z)
        }
        EntityType::LwPolyline(p) => done(
            curve::polyline(p.vertices.iter().map(|v| PolyVertex::new(v.x, v.y, v.bulge)), p.is_closed()),
            p.extrusion_direction.z,
            0.0,
        ),
        EntityType::Polyline(p) if !p.is_3d_polygon_mesh() && !p.is_polyface_mesh() => done(
            curve::polyline(p.vertices().map(|v| PolyVertex { point: xy(&v.location), bulge: v.bulge }), p.is_closed()),
            p.normal.z,
            max_z(p.vertices().map(|v| &v.location)),
        ),
        EntityType::Text(t) => done(dxf_text_geometry(t), t.normal.z, t.location.z.max(t.second_alignment_point.z)),
        EntityType::MText(t) => done(multiline_text(t), 1.0, t.insertion_point.z),
        EntityType::Ellipse(e) => {
            // 단축은 법선 × 장축이다. 기울어진 타원도 XY 평면에 투영한 모양이 된다.
            let (n, a) = (unit_normal(&e.normal), &e.major_axis);
            let minor = Vec2::new(n.y * a.z - n.z * a.y, n.z * a.x - n.x * a.z) * e.minor_axis_ratio;
            Some(Converted {
                shape: Shape::Ellipse {
                    center: xy(&e.center),
                    major: Vec2::new(a.x, a.y),
                    minor,
                    start: e.start_parameter,
                    sweep: curve::full_sweep(e.start_parameter, e.end_parameter),
                },
                normal_z: 1.0,
                z: e.center.z,
            })
        }
        _ => None,
    }
}

fn unit_normal(n: &Vector) -> glam::DVec3 {
    glam::DVec3::new(n.x, n.y, n.z).try_normalize().unwrap_or(glam::DVec3::Z)
}

/// 여러 줄 문자의 기준점에서 첫 줄 왼쪽 기준선을 구한다. `attachment`는 왼쪽 위 0부터 오른쪽 아래 8까지의 순번이다.
pub(crate) fn attached_text(at: Vec2, attachment: usize, height: f64, rotation: f64, content: String) -> Geometry {
    let (width, descent) = (text_width(&content, height), text_descent(&content, height));
    let x = [0.0, -width * 0.5, -width][attachment % 3];
    let y = [-height, (descent - height) * 0.5, descent][attachment / 3 % 3];
    let u = geom::unit(rotation);
    Geometry::Text { position: at + u * x + geom::left(u) * y, height, rotation, content }
}

fn multiline_text(t: &dx::MText) -> Geometry {
    let content = mtext::plain_text(&(t.extended_text.concat() + &t.text));
    let height = t.initial_text_height;
    let rotation = if t.rotation_angle != 0.0 {
        t.rotation_angle.to_radians()
    } else {
        Vec2::new(t.x_axis_direction.x, t.x_axis_direction.y).to_angle()
    };
    use AttachmentPoint::*;
    let attachment = match t.attachment_point {
        TopLeft => 0,
        TopCenter => 1,
        TopRight => 2,
        MiddleLeft => 3,
        MiddleCenter => 4,
        MiddleRight => 5,
        BottomLeft => 6,
        BottomCenter => 7,
        BottomRight => 8,
    };
    attached_text(xy(&t.insertion_point), attachment, height, rotation, content)
}

/// DXF `TEXT`의 정렬 모드(`second_alignment_point`, 수평·수직 정렬, `relative_x_scale_factor`)와 제어 코드/MIF를 반영한다.
fn dxf_text_geometry(t: &dx::Text) -> Geometry {
    use dxf::enums::{HorizontalTextJustification as H, VerticalTextJustification as V};
    let content = mtext::plain_line(&t.value);
    let rotation = t.rotation.to_radians();
    let wf = if t.relative_x_scale_factor.is_finite() && t.relative_x_scale_factor > 0.05 {
        t.relative_x_scale_factor
    } else {
        1.0
    };
    let ins = xy(&t.location);
    let ha = t.horizontal_text_justification;
    let va = t.vertical_text_justification;
    if ha == H::Left && va == V::Baseline {
        return Geometry::Text { position: ins, height: t.text_height, rotation, content };
    }
    let align_pt = xy(&t.second_alignment_point);
    let anchor = if align_pt.is_finite() && (align_pt.length_squared() > 1e-12 || ins.length_squared() <= 1e-12) {
        align_pt
    } else {
        ins
    };
    let est_w = text_width(&content, t.text_height) * wf;
    match ha {
        H::Aligned => {
            let span = anchor - ins;
            let len = span.length();
            if len > 1e-6 && est_w > 1e-6 {
                let height = (t.text_height * len / est_w).clamp(1e-3, t.text_height * 4.0);
                Geometry::Text { position: ins, height, rotation: span.to_angle(), content }
            } else {
                Geometry::Text { position: ins, height: t.text_height, rotation, content }
            }
        }
        H::Fit => {
            let span = anchor - ins;
            let len = span.length();
            if len > 1e-6 && est_w > len {
                let height = (t.text_height * len / est_w).max(1e-3);
                Geometry::Text { position: ins, height, rotation: span.to_angle(), content }
            } else if len > 1e-6 {
                Geometry::Text { position: ins, height: t.text_height, rotation: span.to_angle(), content }
            } else {
                Geometry::Text { position: ins, height: t.text_height, rotation, content }
            }
        }
        _ => {
            let col = match ha {
                H::Center | H::Middle => 1.0,
                H::Right => 2.0,
                _ => 0.0,
            };
            let row_y = match (ha, va) {
                (H::Middle, _) | (_, V::Middle) => -t.text_height * 0.5,
                (_, V::Top) => -t.text_height,
                _ => 0.0,
            };
            let u = geom::unit(rotation);
            let x = -est_w * (col * 0.5);
            Geometry::Text {
                position: anchor + u * x + geom::left(u) * row_y,
                height: t.text_height,
                rotation,
                content,
            }
        }
    }
}

fn type_name(e: &EntityType) -> String {
    let debug = format!("{e:?}");
    debug.split(['(', ' ', '{']).next().unwrap_or("객체").to_uppercase()
}
