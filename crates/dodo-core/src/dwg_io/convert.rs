//! 엔티티별 변환. 원본 좌표를 끝까지 `f64`로 옮기고 단위 환산은 바깥에서 받은 변환에 한 번만 들어 있다.

use super::{Importer, MAX_BLOCK_DEPTH, MAX_WORK, Note, Style, Traits, error};
use crate::dxf_io::curve::{self, Spline};
use crate::dxf_io::hatch::{Boundary, Edge, Hatch};
use crate::dxf_io::{attached_text, mtext};
use crate::entity::text_width;
use crate::geom::{Seg, cross, left, norm_angle, unit};
use crate::{DimensionKind, Geometry, PolyVertex, Result, Vec2};
use acadrust::EntityType;
use acadrust::entities::{self as ac, BoundaryEdge, Dimension};
use acadrust::tables::BlockRecord;
use acadrust::types::{Vector2, Vector3};
use glam::{DAffine2, DMat2, DVec3};
use std::f64::consts::TAU;

/// Z 좌표를 0으로 보는 한도(원본 단위).
const FLAT: f64 = 1e-9;
/// 스플라인 맞춰진 폴리선의 조정점. 화면에는 보이지 않는다.
const SPLINE_CONTROL: i32 = 16;

fn xy(p: &Vector3) -> Vec2 {
    Vec2::new(p.x, p.y)
}
fn v2(p: &Vector2) -> Vec2 {
    Vec2::new(p.x, p.y)
}
fn v3(p: &Vector3) -> DVec3 {
    DVec3::new(p.x, p.y, p.z)
}

/// 객체 좌표계(OCS)를 XY 평면에 투영하는 변환. 축은 AutoCAD의 임의 축 알고리즘으로 정한다.
/// 두 번째 값은 법선이 Z축에서 기울었는지다.
fn ocs(normal: &Vector3, elevation: f64) -> (DAffine2, bool) {
    let n = v3(normal).try_normalize().unwrap_or(DVec3::Z);
    let axis = if n.x.abs() < 1.0 / 64.0 && n.y.abs() < 1.0 / 64.0 { DVec3::Y } else { DVec3::Z };
    let x = axis.cross(n).normalize();
    let y = n.cross(x);
    let tilted = n.x.abs().max(n.y.abs()) > 1e-9;
    let shift = if tilted { n.truncate() * elevation } else { Vec2::ZERO };
    (DAffine2::from_mat2_translation(DMat2::from_cols(x.truncate(), y.truncate()), shift), tilted)
}

fn has_height<'p>(points: impl IntoIterator<Item = &'p Vector3>) -> bool {
    points.into_iter().any(|p| p.z.abs() > FLAT)
}

/// `%%c` 같은 제어 코드와 `\U+XXXX` / `\M+nXXXX`를 글자로 바꾼다.
fn plain_line(raw: &str) -> String {
    let decoded = mtext::decode_mif_escapes(raw);
    let mut out = String::new();
    let mut rest = decoded.as_str();
    while let Some(i) = rest.find("%%") {
        out.push_str(&rest[..i]);
        rest = &rest[i + 2..];
        let Some(code) = rest.chars().next() else {
            out.push_str("%%");
            break;
        };
        match code.to_ascii_lowercase() {
            'c' => out.push('Ø'),
            'd' => out.push('°'),
            'p' => out.push('±'),
            '%' => out.push('%'),
            // 밑줄·윗줄·취소선은 서식이다.
            'u' | 'o' | 'k' => {}
            _ => {
                out.push_str("%%");
                continue;
            }
        }
        rest = &rest[code.len_utf8()..];
    }
    out.push_str(rest);
    let mut pos = 0;
    while pos + 7 <= out.len() {
        let slice = &out[pos..];
        let Some(rel) = slice.find('\\') else { break };
        let at = pos + rel;
        let is_unicode = out.get(at..at + 3).is_some_and(|p| p.eq_ignore_ascii_case("\\U+"));
        if is_unicode
            && let Some(c) =
                out.get(at + 3..at + 7).and_then(|h| u32::from_str_radix(h, 16).ok()).and_then(char::from_u32)
        {
            let mut buf = [0; 4];
            let ch = c.encode_utf8(&mut buf);
            out.replace_range(at..at + 7, ch);
            pos = at + ch.len();
        } else {
            let next = out[at..].chars().next().map_or(1, char::len_utf8);
            pos = at + next;
        }
    }
    out
}

/// AutoCAD `TEXT`의 정렬 모드(`alignment_point`, 수평·수직 정렬, `width_factor`)를 기준선 좌하단으로 변환한다.
fn aligned_text_geometry(t: &ac::Text) -> Geometry {
    let content = plain_line(&t.value);
    let wf = if t.width_factor.is_finite() && t.width_factor > 0.05 { t.width_factor } else { 1.0 };
    let ins = xy(&t.insertion_point);
    let ha = t.horizontal_alignment;
    let va = t.vertical_alignment;
    if ha == ac::TextHorizontalAlignment::Left && va == ac::TextVerticalAlignment::Baseline {
        return Geometry::Text { position: ins, height: t.height, rotation: t.rotation, content };
    }
    let align_pt = t.alignment_point.map(|p| xy(&p)).filter(|p| p.is_finite());
    // 정렬점이 (0, 0)이고 삽입점이 원점이 아닌 구버전/비정상 데이터는 삽입점을 사용한다.
    let anchor = align_pt.filter(|p| p.length_squared() > 1e-12 || ins.length_squared() <= 1e-12).unwrap_or(ins);
    let est_w = text_width(&content, t.height) * wf;
    match ha {
        ac::TextHorizontalAlignment::Aligned => {
            let span = anchor - ins;
            let len = span.length();
            if len > 1e-6 && est_w > 1e-6 {
                let height = (t.height * len / est_w).clamp(1e-3, t.height * 4.0);
                Geometry::Text { position: ins, height, rotation: span.to_angle(), content }
            } else {
                Geometry::Text { position: ins, height: t.height, rotation: t.rotation, content }
            }
        }
        ac::TextHorizontalAlignment::Fit => {
            let span = anchor - ins;
            let len = span.length();
            if len > 1e-6 && est_w > len {
                let height = (t.height * len / est_w).max(1e-3);
                Geometry::Text { position: ins, height, rotation: span.to_angle(), content }
            } else if len > 1e-6 {
                Geometry::Text { position: ins, height: t.height, rotation: span.to_angle(), content }
            } else {
                Geometry::Text { position: ins, height: t.height, rotation: t.rotation, content }
            }
        }
        _ => {
            let col = match ha {
                ac::TextHorizontalAlignment::Center | ac::TextHorizontalAlignment::Middle => 1.0,
                ac::TextHorizontalAlignment::Right => 2.0,
                _ => 0.0,
            };
            let row_y = match (ha, va) {
                (ac::TextHorizontalAlignment::Middle, _) | (_, ac::TextVerticalAlignment::Middle) => -t.height * 0.5,
                (_, ac::TextVerticalAlignment::Top) => -t.height,
                // Baseline / Bottom 모두 기준선 근처를 기준으로 삼는다.
                _ => 0.0,
            };
            let u = unit(t.rotation);
            let x = -est_w * (col * 0.5);
            Geometry::Text {
                position: anchor + u * x + left(u) * row_y,
                height: t.height,
                rotation: t.rotation,
                content,
            }
        }
    }
}

/// 맞춤점을 지나는 C2 3차 스플라인. 끝 접선이 없으면 그 끝의 곡률을 0으로 둔다.
fn through_points(points: &[Vector3], begin: &Vector3, end: &Vector3) -> Option<Spline> {
    let mut q: Vec<Vec2> = points.iter().map(xy).collect();
    q.dedup_by(|a, b| a.distance(*b) <= 1e-9);
    let n = q.len();
    if n < 3 || !q.iter().all(|p| p.is_finite()) {
        return None;
    }
    let h: Vec<f64> = q.windows(2).map(|w| w[0].distance(w[1])).collect();
    // 마디의 미분값에 대한 삼중대각 방정식: (아래, 대각, 위, 우변).
    let slope = |i: usize| (q[i + 1] - q[i]) / h[i];
    let mut rows: Vec<(f64, f64, f64, Vec2)> = vec![(0.0, 2.0, 1.0, slope(0) * 3.0)];
    rows.extend((1..n - 1).map(|i| {
        let (a, b) = (1.0 / h[i - 1], 1.0 / h[i]);
        (a, 2.0 * (a + b), b, (slope(i - 1) * a + slope(i) * b) * 3.0)
    }));
    rows.push((1.0, 2.0, 0.0, slope(n - 2) * 3.0));
    for (row, tangent) in [(0, begin), (n - 1, end)] {
        if let Some(t) = xy(tangent).try_normalize() {
            rows[row] = (0.0, 1.0, 0.0, t);
        }
    }
    for i in 1..n {
        let k = rows[i].0 / rows[i - 1].1;
        rows[i].1 -= k * rows[i - 1].2;
        rows[i].3 = rows[i].3 - rows[i - 1].3 * k;
    }
    let mut d = vec![Vec2::ZERO; n];
    for i in (0..n).rev() {
        let next = if i + 1 < n { d[i + 1] } else { Vec2::ZERO };
        d[i] = (rows[i].3 - next * rows[i].2) / rows[i].1;
    }
    // 마디를 세 번씩 겹치면 구간마다 베지에 곡선이 된다.
    let (mut control, mut knots, mut u) = (vec![q[0]], vec![0.0; 4], 0.0);
    for i in 0..n - 1 {
        control.extend([q[i] + d[i] * (h[i] / 3.0), q[i + 1] - d[i + 1] * (h[i] / 3.0), q[i + 1]]);
        u += h[i];
        knots.extend([u; 3]);
    }
    knots.push(u);
    Some(Spline { degree: 3, knots, control, weights: vec![] })
}

fn hatch_edge(e: &BoundaryEdge) -> Edge {
    match e {
        BoundaryEdge::Line(l) => Edge::Seg(Seg::line(v2(&l.start), v2(&l.end))),
        BoundaryEdge::CircularArc(a) => {
            // 시계 방향 호는 각도의 부호를 뒤집어 저장한다.
            let sign = if a.counter_clockwise { 1.0 } else { -1.0 };
            Edge::Seg(Seg::Arc {
                center: v2(&a.center),
                radius: a.radius,
                start: a.start_angle * sign,
                sweep: curve::full_sweep(a.start_angle, a.end_angle) * sign,
            })
        }
        BoundaryEdge::EllipticArc(a) => Edge::Ellipse {
            center: v2(&a.center),
            major: v2(&a.major_axis_endpoint),
            ratio: a.minor_axis_ratio,
            start: a.start_angle,
            end: a.end_angle,
            clockwise: !a.counter_clockwise,
        },
        BoundaryEdge::Spline(s) => Edge::Spline(Spline {
            degree: usize::try_from(s.degree).unwrap_or(0),
            knots: s.knots.clone(),
            control: s.control_points.iter().map(xy).collect(),
            weights: if s.rational { s.control_points.iter().map(|p| p.z).collect() } else { vec![] },
        }),
        BoundaryEdge::Polyline(_) => Edge::Unknown,
    }
}

fn hatch(h: &ac::Hatch) -> Hatch {
    let boundaries = h.paths.iter().filter(|p| !p.edges.is_empty()).map(|p| match &p.edges[..] {
        [BoundaryEdge::Polyline(line)] => {
            Boundary::Polyline(line.vertices.iter().map(|v| PolyVertex::new(v.x, v.y, v.z)).collect())
        }
        edges => Boundary::Edges(edges.iter().map(hatch_edge).collect()),
    });
    Hatch { normal_z: h.normal.z, elevation: h.elevation, boundaries: boundaries.collect(), truncated: false }
}

/// 치수를 다시 그릴 형상. 정의점은 이미 월드 mm다.
struct Redrawn {
    kind: DimensionKind,
    /// 측정값 대신 쓸 글자. `None`이면 커널이 형상에서 잰 값을 쓴다.
    label: Option<String>,
    extensions: Vec<(Vec2, Vec2)>,
}

fn angular(vertex: Vec2, a: Vec2, b: Vec2, on_arc: Vec2) -> Redrawn {
    let angle = |p: Vec2| (p - vertex).to_angle();
    // 두 변이 만드는 두 구역 가운데 치수 호의 점이 있는 쪽을 잰다.
    let (mut start, mut sweep) = (angle(a), norm_angle(angle(b) - angle(a)));
    if norm_angle(angle(on_arc) - start) > sweep {
        (start, sweep) = (angle(b), TAU - sweep);
    }
    let radius = vertex.distance(on_arc);
    Redrawn { kind: DimensionKind::Angular { vertex, radius, start, sweep }, label: None, extensions: vec![] }
}

/// 두 직선의 교점.
fn intersection(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> Option<Vec2> {
    let (u, v) = (b - a, d - c);
    let det = cross(u, v);
    (det.abs() > 1e-12 * u.length() * v.length()).then(|| a + u * (cross(c - a, v) / det))
}

/// 치수선이 `direction` 방향으로 `through`를 지나는 길이 치수.
fn linear(a: Vec2, b: Vec2, direction: Vec2, through: Vec2) -> Redrawn {
    let onto = |p: Vec2| through + direction * (p - through).dot(direction);
    let (pa, pb) = (onto(a), onto(b));
    if direction.dot((b - a).normalize_or_zero()).abs() > 1.0 - 1e-9 {
        let offset = left((b - a).normalize_or_zero()).dot(through - a);
        return Redrawn { kind: DimensionKind::Linear { a, b, offset }, label: None, extensions: vec![] };
    }
    Redrawn {
        kind: DimensionKind::Linear { a: pa, b: pb, offset: 0.0 },
        label: None,
        extensions: vec![(a, pa), (b, pb)],
    }
}

/// 표시 블록이 없는 치수를 정의점으로 재구성한다. 지원하지 않는 종류는 `None`.
fn redraw(d: &Dimension, m: &DAffine2) -> Option<Redrawn> {
    let at = |p: &Vector3| m.transform_point2(xy(p));
    Some(match d {
        Dimension::Aligned(d) => {
            let (a, b) = (at(&d.first_point), at(&d.second_point));
            linear(a, b, (b - a).normalize_or_zero(), at(&d.definition_point))
        }
        Dimension::Linear(d) => {
            let flip = ocs(&d.base.normal, 0.0).0;
            let direction = m.transform_vector2(flip.transform_vector2(unit(d.rotation))).normalize_or_zero();
            linear(at(&d.first_point), at(&d.second_point), direction, at(&d.definition_point))
        }
        Dimension::Radius(d) => Redrawn {
            kind: DimensionKind::Radius { center: at(&d.angle_vertex), edge: at(&d.definition_point) },
            label: None,
            extensions: vec![],
        },
        Dimension::Diameter(d) => {
            let (a, b) = (at(&d.angle_vertex), at(&d.definition_point));
            let center = (a + b) * 0.5;
            Redrawn {
                kind: DimensionKind::Radius { center, edge: b },
                label: Some(format!("Ø{:.2}", a.distance(b))),
                extensions: vec![(center, a)],
            }
        }
        Dimension::Angular3Pt(d) => {
            angular(at(&d.angle_vertex), at(&d.first_point), at(&d.second_point), at(&d.definition_point))
        }
        Dimension::Angular2Ln(d) => {
            let (a, b) = (at(&d.first_point), at(&d.second_point));
            let (c, e) = (at(&d.angle_vertex), at(&d.definition_point));
            let vertex = intersection(a, b, c, e)?;
            let on_arc = at(&d.dimension_arc);
            // 직선은 양쪽으로 뻗으므로 치수 호의 점을 끼는 반직선 한 쌍을 고른다.
            let (mut u, mut v) = ((b - a).normalize_or_zero(), (e - c).normalize_or_zero());
            let w = on_arc - vertex;
            if cross(w, v) * cross(u, v) < 0.0 {
                u = -u;
            }
            if cross(u, w) * cross(u, v) < 0.0 {
                v = -v;
            }
            angular(vertex, vertex + u, vertex + v, on_arc)
        }
        Dimension::Ordinate(d) => {
            let (origin, tip) = (at(&d.definition_point), at(&d.feature_location));
            let distance = if d.is_ordinate_type_x { tip.x - origin.x } else { tip.y - origin.y };
            Redrawn {
                kind: DimensionKind::Leader { tip, elbow: at(&d.leader_endpoint) },
                label: Some(format!("{:.2}", distance.abs())),
                extensions: vec![],
            }
        }
        Dimension::Arc(_) | Dimension::LargeRadial(_) => return None,
    })
}

impl<'a> Importer<'a> {
    /// `m`은 객체가 놓인 좌표계에서 월드 mm로 가는 변환, `parent`는 이 객체를 담은 INSERT의 속성이다.
    pub(super) fn add(&mut self, e: &'a EntityType, m: &DAffine2, parent: Option<&Style>) -> Result<()> {
        self.spend(1)?;
        let common = e.common();
        if common.invisible {
            self.count(Note::Hidden);
            return Ok(());
        }
        // 치수 블록의 점은 정의점 표시이고, 블록 안의 속성 정의는 틀일 뿐 도면에 보이지 않는다.
        match e {
            EntityType::Point(_) if parent.is_some_and(|p| p.dimension) => return Ok(()),
            EntityType::AttributeDefinition(_) if !self.path.is_empty() => return Ok(()),
            EntityType::Viewport(_) | EntityType::Block(_) | EntityType::BlockEnd(_) | EntityType::Seqend(_) => {
                return Ok(());
            }
            _ => {}
        }
        let s = self.style(common, parent);
        match e {
            EntityType::Line(l) => {
                let g = Geometry::Line { a: xy(&l.start), b: xy(&l.end) };
                self.place(&s, &g, m, has_height([&l.start, &l.end]))
            }
            EntityType::Circle(c) => {
                let g = Geometry::Circle { center: xy(&c.center), radius: c.radius };
                self.place_ocs(&s, &g, m, &c.normal, c.center.z)
            }
            EntityType::Arc(a) => {
                let sweep = curve::full_sweep(a.start_angle, a.end_angle);
                let g = Geometry::Arc { center: xy(&a.center), radius: a.radius, start: a.start_angle, sweep };
                self.place_ocs(&s, &g, m, &a.normal, a.center.z)
            }
            EntityType::LwPolyline(p) => {
                let vertices = p.vertices.iter().map(|v| PolyVertex { point: v2(&v.location), bulge: v.bulge });
                self.place_ocs(&s, &curve::polyline(vertices, p.is_closed), m, &p.normal, p.elevation)
            }
            EntityType::Polyline2D(p) => {
                let shown = p.vertices.iter().filter(|v| i32::from(v.flags.bits()) & SPLINE_CONTROL == 0);
                let vertices = shown.map(|v| PolyVertex { point: xy(&v.location), bulge: v.bulge });
                self.place_ocs(&s, &curve::polyline(vertices, p.flags.is_closed()), m, &p.normal, p.elevation)
            }
            EntityType::Polyline(p) => {
                let shown = p.vertices.iter().filter(|v| i32::from(v.flags.bits()) & SPLINE_CONTROL == 0);
                self.path3d(&s, shown.map(|v| &v.location), p.flags.is_closed(), m)
            }
            EntityType::Polyline3D(p) if !p.flags.is_3d_mesh && !p.flags.is_polyface_mesh => {
                let shown = p.vertices.iter().filter(|v| v.flags & SPLINE_CONTROL == 0);
                self.path3d(&s, shown.map(|v| &v.position), p.flags.closed, m)
            }
            EntityType::Ellipse(e) => {
                // 단축은 법선 × 장축이다. 기울어진 타원도 XY 평면에 투영한 모양이 된다.
                let normal = v3(&e.normal).try_normalize().unwrap_or(DVec3::Z);
                let minor = normal.cross(v3(&e.major_axis)).truncate() * e.minor_axis_ratio;
                let sweep = curve::full_sweep(e.start_parameter, e.end_parameter);
                let points = curve::ellipse(xy(&e.center), xy(&e.major_axis), minor, e.start_parameter, sweep, m);
                let flattened = has_height([&e.center, &e.major_axis]) || normal.z.abs() < 1.0 - 1e-9;
                self.push(&s, curve::from_points(points), Traits { curve: true, flattened, construction: false })
            }
            EntityType::Spline(c) => self.spline(&s, c, m),
            EntityType::Text(t) => {
                let g = aligned_text_geometry(t);
                let z = t.alignment_point.map_or(t.insertion_point.z, |a| t.insertion_point.z.max(a.z));
                self.place_ocs(&s, &g, m, &t.normal, z)
            }
            EntityType::MText(t) => self.mtext(&s, t, m),
            EntityType::AttributeEntity(a) => self.attribute(&s, a, m),
            EntityType::Hatch(h) => {
                if !s.dimension {
                    self.count(Note::Fill);
                }
                let (frame, tilted) = ocs(&h.normal, h.elevation);
                let (contours, broken) = hatch(h).contours(&(*m * frame));
                if broken > 0 {
                    self.count(Note::HatchBoundary);
                }
                let mut flattened = tilted || h.elevation.abs() > FLAT;
                for g in contours {
                    // 해치 경계는 대개 이미 있는 윤곽과 겹치므로 자동 돌출 단면에서는 뺀다.
                    self.push(&s, g, Traits { curve: false, flattened, construction: true })?;
                    flattened = false;
                }
                Ok(())
            }
            EntityType::Solid(q) => {
                if !s.dimension {
                    self.count(Note::Fill);
                }
                // SOLID의 셋째·넷째 점은 나비 모양 순서로 저장된다.
                let corners = [&q.first_corner, &q.second_corner, &q.fourth_corner, &q.third_corner];
                let g = curve::polyline(corners.map(|p| PolyVertex { point: xy(p), bulge: 0.0 }), true);
                self.place_ocs(&s, &g, m, &q.normal, q.first_corner.z)
            }
            EntityType::Face3D(f) => {
                self.path3d(&s, [&f.first_corner, &f.second_corner, &f.third_corner, &f.fourth_corner], true, m)
            }
            EntityType::Leader(l) => {
                // 주석 문자는 별도 객체로 저장되므로 지시선만 옮긴다.
                let g = curve::polyline(l.vertices.iter().map(|v| PolyVertex { point: xy(v), bulge: 0.0 }), false);
                let curve = matches!(l.path_type, ac::LeaderPathType::Spline) && l.vertices.len() > 2;
                let flattened = has_height(&l.vertices);
                self.push(&s, curve::transform(&g, m), Traits { curve, flattened, construction: true })
            }
            EntityType::Dimension(d) => self.dimension(&s, d, m),
            EntityType::Table(tb) => self.table(&s, tb, m),
            EntityType::MultiLeader(ml) => self.multileader(&s, ml, m),
            EntityType::MLine(ml) => {
                let closed = ml.flags.contains(ac::MLineFlags::CLOSED);
                self.path3d(&s, ml.vertices.iter().map(|v| &v.position), closed, m)
            }
            EntityType::Insert(i) => self.insert(&s, i, m, parent),
            other => {
                self.count(Note::Unsupported(other.as_entity().entity_type()));
                Ok(())
            }
        }
    }

    /// 월드 좌표로 저장된 형상을 옮긴다.
    fn place(&mut self, s: &Style, g: &Geometry, m: &DAffine2, flattened: bool) -> Result<()> {
        let round = !matches!(g, Geometry::Text { .. }) && g.segments().iter().any(|s| matches!(s, Seg::Arc { .. }));
        let curve = round && curve::similarity(m).is_none();
        self.push(s, curve::transform(g, m), Traits { curve, flattened, construction: false })
    }

    /// 객체 좌표계로 저장된 형상을 옮긴다. 법선이 −Z이면 X축이 뒤집혀 호의 방향도 함께 바뀐다.
    fn place_ocs(&mut self, s: &Style, g: &Geometry, m: &DAffine2, normal: &Vector3, elevation: f64) -> Result<()> {
        let (frame, tilted) = ocs(normal, elevation);
        self.place(s, g, &(*m * frame), tilted || elevation.abs() > FLAT)
    }

    fn path3d<'p>(
        &mut self,
        s: &Style,
        points: impl IntoIterator<Item = &'p Vector3>,
        closed: bool,
        m: &DAffine2,
    ) -> Result<()> {
        let points: Vec<_> = points.into_iter().collect();
        let flattened = has_height(points.iter().copied());
        let g = curve::polyline(points.into_iter().map(|p| PolyVertex { point: xy(p), bulge: 0.0 }), closed);
        self.place(s, &g, m, flattened)
    }

    fn spline(&mut self, s: &Style, c: &ac::Spline, m: &DAffine2) -> Result<()> {
        let traits = Traits {
            curve: true,
            flattened: has_height(c.control_points.iter().chain(&c.fit_points)),
            construction: false,
        };
        let stored = Spline {
            degree: usize::try_from(c.degree).unwrap_or(0),
            knots: c.knots.clone(),
            control: c.control_points.iter().map(xy).collect(),
            weights: c.weights.clone(),
        };
        let fitted = || through_points(&c.fit_points, &c.begin_tangent, &c.end_tangent)?.flatten(m);
        if let Some(points) = stored.flatten(m).or_else(fitted) {
            return self.push(s, curve::from_points(points), traits);
        }
        // 매듭이 잘못된 곡선은 점을 그대로 잇는다. 유효한 점이 모자라면 push가 거른다.
        let points = if c.control_points.len() > 1 { &c.control_points } else { &c.fit_points };
        let points = points.iter().map(xy).filter(|p| p.is_finite()).map(|p| m.transform_point2(p)).collect();
        self.push(s, curve::from_points(points), traits)
    }

    fn mtext(&mut self, s: &Style, t: &ac::MText, m: &DAffine2) -> Result<()> {
        let content = mtext::plain_text(&t.value);
        let attachment = (t.attachment_point as usize).saturating_sub(1);
        let g = attached_text(xy(&t.insertion_point), attachment, t.height, t.rotation, content);
        self.place(s, &g, m, has_height([&t.insertion_point]))
    }

    fn attribute(&mut self, s: &Style, a: &ac::AttributeEntity, m: &DAffine2) -> Result<()> {
        if a.flags.invisible {
            self.count(Note::Hidden);
            return Ok(());
        }
        if let Some(t) = &a.embedded_mtext {
            return self.mtext(s, t, m);
        }
        let content = plain_line(&a.value);
        if content.trim().is_empty() {
            return Ok(());
        }
        let g = Geometry::Text { position: xy(&a.insertion_point), height: a.height, rotation: a.rotation, content };
        self.place_ocs(s, &g, m, &a.normal, a.insertion_point.z)
    }

    /// 표시 블록이 있으면 그 내용만, 없으면 정의점으로 만든 치수만 넣는다.
    fn dimension(&mut self, s: &Style, d: &'a Dimension, m: &DAffine2) -> Result<()> {
        let base = d.base();
        let doc = self.doc;
        if let Some(block) = super::find_block(doc, &base.block_name)
            && block.entity_handles.iter().any(|h| doc.get_entity(*h).is_some())
        {
            if self.enter(block) {
                self.count(Note::Dimension);
                let m = *m * DAffine2::from_translation(-xy(&block.base_point));
                self.contents(block, &m, &Style { dimension: true, ..*s })?;
                self.path.pop();
            }
            return Ok(());
        }
        let Some(r) = redraw(d, m) else {
            self.count(Note::Unsupported(d_name(d)));
            return Ok(());
        };
        let measured =
            r.label.clone().or_else(|| Geometry::Dimension { dimension: r.kind.clone(), text: None }.dimension_label());
        let text = match base.text_override().map(mtext::plain_text) {
            Some(text) if !text.is_empty() => Some(text.replace("<>", &measured.unwrap_or_default())),
            _ => r.label,
        };
        let construction = Traits { construction: true, ..Default::default() };
        for (a, b) in r.extensions {
            if a.distance(b) > 1e-6 {
                self.push(s, Geometry::Line { a, b }, construction)?;
            }
        }
        self.push(s, Geometry::Dimension { dimension: r.kind, text }, construction)
    }

    /// `ACAD_TABLE`: 익명 블록(`*T...`)이 있으면 그대로 전개하고, 없으면 행/열 격자와 셀 문자를 그린다.
    fn table(&mut self, s: &Style, tb: &'a ac::Table, m: &DAffine2) -> Result<()> {
        let doc = self.doc;
        let block = tb
            .block_record_handle
            .and_then(|h| super::find_block_by_handle(doc, h))
            .or_else(|| super::find_block(doc, &tb.block_name));
        if let Some(block) = block
            && block.entity_handles.iter().any(|h| doc.get_entity(*h).is_some())
        {
            if self.enter(block) {
                let (frame, _) = ocs(&tb.normal, tb.insertion_point.z);
                let angle = xy(&tb.horizontal_direction).try_normalize().map_or(0.0, Vec2::to_angle);
                let placed = *m
                    * frame
                    * DAffine2::from_angle_translation(angle, xy(&tb.insertion_point))
                    * DAffine2::from_translation(-xy(&block.base_point));
                self.contents(block, &placed, s)?;
                self.path.pop();
            }
            return Ok(());
        }
        // 블록 캐시가 없는 테이블은 행/열 격자와 셀 텍스트를 직접 복원한다.
        let (frame, tilted) = ocs(&tb.normal, tb.insertion_point.z);
        let angle = xy(&tb.horizontal_direction).try_normalize().map_or(0.0, Vec2::to_angle);
        let local = *m * frame * DAffine2::from_angle_translation(angle, xy(&tb.insertion_point));
        let col_widths: Vec<f64> = tb.columns.iter().map(|c| c.width.max(0.0)).collect();
        let total_w: f64 = col_widths.iter().sum();
        let row_heights: Vec<f64> = tb.rows.iter().map(|r| r.height.max(0.0)).collect();
        let total_h: f64 = row_heights.iter().sum();
        let mut y = 0.0;
        let mut xs = vec![0.0];
        for w in &col_widths {
            xs.push(xs.last().unwrap() + w);
        }
        if total_w > 1e-6 && total_h > 1e-6 {
            let mut ry = 0.0;
            for h in std::iter::once(&0.0).chain(row_heights.iter()) {
                ry -= h;
                let g = Geometry::Line { a: Vec2::new(0.0, ry), b: Vec2::new(total_w, ry) };
                self.push(s, curve::transform(&g, &local), Traits { flattened: tilted, ..Default::default() })?;
            }
            for &x in &xs {
                let g = Geometry::Line { a: Vec2::new(x, 0.0), b: Vec2::new(x, -total_h) };
                self.push(s, curve::transform(&g, &local), Traits { flattened: tilted, ..Default::default() })?;
            }
        }
        for row in &tb.rows {
            let rh = row.height.max(1.0);
            for (ci, cell) in row.cells.iter().enumerate() {
                let x = xs.get(ci).copied().unwrap_or(0.0);
                let cw = col_widths.get(ci).copied().unwrap_or(0.0);
                let content = cell.contents.iter().find_map(|c| {
                    let raw =
                        if !c.value.formatted_value.is_empty() { &c.value.formatted_value } else { &c.value.text };
                    let clean = mtext::plain_text(raw);
                    (!clean.trim().is_empty()).then_some((clean, c.text_height))
                });
                if let Some((text, th)) = content {
                    let h = if th.is_finite() && th > 0.05 { th } else { (rh * 0.45).max(1.0) };
                    let pos = Vec2::new(x + (cw * 0.5).max(0.0), y - rh * 0.5);
                    let g = attached_text(pos, 4, h, 0.0, text);
                    self.push(s, curve::transform(&g, &local), Traits { flattened: tilted, ..Default::default() })?;
                }
            }
            y -= rh;
        }
        Ok(())
    }

    /// `MLEADER`: 지시선 경로(개방 폴리선)와 주석 MTEXT 또는 블록 콘텐츠를 옮긴다.
    fn multileader(&mut self, s: &Style, ml: &'a ac::MultiLeader, m: &DAffine2) -> Result<()> {
        let ctx = &ml.context;
        let construction = Traits { construction: true, ..Default::default() };
        for root in &ctx.leader_roots {
            for line in &root.lines {
                let mut pts: Vec<Vec2> = line.points.iter().map(xy).collect();
                if let Some(conn) = Some(xy(&root.connection_point))
                    && pts.last().is_some_and(|p| p.distance(conn) > 1e-6)
                {
                    pts.push(conn);
                }
                if root.landing_distance.abs() > 1e-6
                    && let Some(dir) = xy(&root.direction).try_normalize()
                {
                    let end = xy(&root.connection_point) + dir * root.landing_distance;
                    if pts.last().is_some_and(|p| p.distance(end) > 1e-6) {
                        pts.push(end);
                    }
                }
                if pts.len() >= 2 {
                    let g = curve::polyline(pts.into_iter().map(|point| PolyVertex { point, bulge: 0.0 }), false);
                    let flattened = has_height(&line.points);
                    self.push(s, curve::transform(&g, m), Traits { flattened, ..construction })?;
                }
            }
        }
        if ctx.has_text_contents && !ctx.text_string.trim().is_empty() {
            let content = mtext::plain_text(&ctx.text_string);
            if !content.trim().is_empty() {
                let h = if ctx.text_height.is_finite() && ctx.text_height > 1e-6 { ctx.text_height } else { 2.5 };
                let rot = if ctx.text_rotation.abs() > 1e-9 {
                    ctx.text_rotation
                } else {
                    xy(&ctx.text_direction).try_normalize().map_or(0.0, Vec2::to_angle)
                };
                let attachment = (ctx.text_attachment_point as usize).saturating_sub(1);
                let g = attached_text(xy(&ctx.text_location), attachment, h, rot, content);
                let flattened = has_height([&ctx.text_location]);
                self.push(s, curve::transform(&g, m), Traits { flattened, ..construction })?;
            }
        } else if ctx.has_block_contents
            && let Some(handle) = ctx.block_content_handle
            && let Some(block) = super::find_block_by_handle(self.doc, handle)
            && self.enter(block)
        {
            let (frame, _) = ocs(&ctx.block_content_normal, ctx.block_content_location.z);
            let placed =
                *m * frame * DAffine2::from_angle_translation(ctx.block_rotation, xy(&ctx.block_content_location));
            let local = DAffine2::from_scale(Vec2::new(ctx.block_content_scale.x, ctx.block_content_scale.y))
                * DAffine2::from_translation(-xy(&block.base_point));
            self.contents(block, &(placed * local), s)?;
            self.path.pop();
        }
        Ok(())
    }

    /// 블록에 들어갈 수 있으면 경로에 올린다. 순환과 과도한 중첩은 이 참조만 건너뛴다.
    fn enter(&mut self, block: &BlockRecord) -> bool {
        let id = block.handle.value();
        let refused = if self.path.contains(&id) {
            Note::Cycle
        } else if self.path.len() >= MAX_BLOCK_DEPTH {
            Note::Depth
        } else {
            self.path.push(id);
            return true;
        };
        self.count(refused);
        false
    }

    fn contents(&mut self, block: &BlockRecord, m: &DAffine2, s: &Style) -> Result<()> {
        let doc = self.doc;
        // 빈 블록의 거대한 배열도 끝나도록 칸마다 한 번은 센다.
        self.spend(1)?;
        block.entity_handles.iter().filter_map(|h| doc.get_entity(*h)).try_for_each(|e| self.add(e, m, Some(s)))
    }

    fn insert(&mut self, s: &Style, i: &'a ac::Insert, m: &DAffine2, parent: Option<&Style>) -> Result<()> {
        let doc = self.doc;
        let Some(block) = super::find_block(doc, &i.block_name) else {
            self.count(Note::MissingBlock);
            return Ok(());
        };
        if (block.flags.is_xref || block.flags.is_xref_overlay) && block.entity_handles.is_empty() {
            self.count(Note::ExternalReference);
            return Ok(());
        }
        let (rows, columns) = (usize::from(i.row_count.max(1)), usize::from(i.column_count.max(1)));
        let cells = rows.checked_mul(columns).unwrap_or(usize::MAX);
        if self.work.saturating_add(cells.saturating_mul(block.entity_handles.len() + 1)) > MAX_WORK {
            return Err(error("블록을 펼친 결과가 너무 커서 열 수 없습니다."));
        }
        if self.enter(block) {
            let (frame, _) = ocs(&i.normal, i.insert_point.z);
            // 배열 간격은 축척과 무관하고 회전만 따른다.
            let placed = *m * frame * DAffine2::from_angle_translation(i.rotation, xy(&i.insert_point));
            let local = DAffine2::from_scale(Vec2::new(i.x_scale(), i.y_scale()))
                * DAffine2::from_translation(-xy(&block.base_point));
            for cell in 0..cells {
                let (row, column) = ((cell / columns) as f64, (cell % columns) as f64);
                let shift = DAffine2::from_translation(Vec2::new(column * i.column_spacing, row * i.row_spacing));
                self.contents(block, &(placed * shift * local), s)?;
            }
            self.path.pop();
        }
        // 속성 문자는 블록이 아니라 INSERT가 놓인 좌표계에 있다.
        for a in &i.attributes {
            self.spend(1)?;
            let s = self.style(&a.common, parent);
            self.attribute(&s, a, m)?;
        }
        Ok(())
    }
}

fn d_name(d: &Dimension) -> &'static str {
    if matches!(d, Dimension::Arc(_)) { "ARC_DIMENSION" } else { "LARGE_RADIAL_DIMENSION" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_codes_become_characters() {
        for (raw, plain) in [
            ("%%c50 %%p0.1 45%%D", "Ø50 ±0.1 45°"),
            ("%%u밑줄%%u 100%%%", "밑줄 100%"),
            ("%%", "%%"),
            ("%%가", "%%가"),
            (r"\U+D55C글 \U+ZZZZ", r"한글 \U+ZZZZ"),
        ] {
            assert_eq!(plain_line(raw), plain, "{raw}");
        }
    }

    /// 접선을 준 맞춤 스플라인은 모든 맞춤점을 지나고 끝 방향을 지킨다.
    #[test]
    fn fitted_spline_passes_through_points() {
        let p = |x, y| Vector3::new(x, y, 0.0);
        let points = [p(0.0, 0.0), p(10.0, 8.0), p(25.0, -3.0), p(40.0, 5.0)];
        for (begin, end) in [(Vector3::ZERO, Vector3::ZERO), (p(0.0, 2.0), p(3.0, 0.0))] {
            let line = through_points(&points, &begin, &end).unwrap().flatten(&DAffine2::IDENTITY).unwrap();
            for q in &points {
                assert!(line.iter().any(|v| v.distance(xy(q)) < 1e-9), "{q:?}");
            }
            if let Some(t) = xy(&begin).try_normalize() {
                assert!((line[1] - line[0]).normalize().dot(t) > 0.99);
            }
        }
        assert!(through_points(&points[..2], &Vector3::ZERO, &Vector3::ZERO).is_none());
    }

    #[test]
    fn reversed_normal_flips_x() {
        let (m, tilted) = ocs(&Vector3::new(0.0, 0.0, -1.0), 7.0);
        assert!(!tilted && m.transform_point2(Vec2::new(3.0, 4.0)).distance(Vec2::new(-3.0, 4.0)) < 1e-12);
        assert_eq!(ocs(&Vector3::new(0.0, 0.0, 1.0), 7.0).0, DAffine2::IDENTITY);
    }
}
