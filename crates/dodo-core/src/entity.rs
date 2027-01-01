use crate::geom::{Aabb, EPS, Seg, Similarity, left, unit};
use crate::{CadError, EntityId, LayerId, Result, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PolyVertex {
    pub point: Vec2,
    /// 다음 정점까지의 bulge(= tan(중심각/4)). 0이면 직선.
    #[serde(default)]
    pub bulge: f64,
}

impl PolyVertex {
    pub fn new(x: f64, y: f64, bulge: f64) -> Self {
        Self { point: Vec2::new(x, y), bulge }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum DimensionKind {
    /// 두 점 사이 정렬 치수. `offset`은 `a→b`의 왼쪽 방향 거리(mm).
    Linear { a: Vec2, b: Vec2, offset: f64 },
    /// 반지름 치수. `edge`는 원주 위의 점.
    Radius { center: Vec2, edge: Vec2 },
    /// 꼭짓점 기준 각도 치수. `start`에서 반시계로 `sweep`(라디안).
    Angular { vertex: Vec2, radius: f64, start: f64, sweep: f64 },
    /// 지시선. `tip`에서 `elbow`를 거쳐 가로로 꺾인다.
    Leader { tip: Vec2, elbow: Vec2 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum Geometry {
    Line {
        a: Vec2,
        b: Vec2,
    },
    Circle {
        center: Vec2,
        radius: f64,
    },
    /// 항상 반시계(`sweep > 0`)로 저장한다. 각도는 라디안.
    Arc {
        center: Vec2,
        radius: f64,
        start: f64,
        sweep: f64,
    },
    Polyline {
        vertices: Vec<PolyVertex>,
        closed: bool,
    },
    Rectangle {
        center: Vec2,
        width: f64,
        height: f64,
        rotation: f64,
    },
    Dimension {
        #[serde(flatten)]
        dimension: DimensionKind,
        /// 측정값 대신 표시할 문자열.
        #[serde(default)]
        text: Option<String>,
    },
    Text {
        position: Vec2,
        height: f64,
        rotation: f64,
        content: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    pub id: EntityId,
    pub layer: LayerId,
    /// 표시 전용 보조 형상. 돌출 단면에서 제외한다.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub construction: bool,
    pub geometry: Geometry,
}

impl Geometry {
    pub fn rect_from_corners(a: Vec2, b: Vec2) -> Self {
        let d = (b - a).abs();
        Self::Rectangle { center: (a + b) * 0.5, width: d.x, height: d.y, rotation: 0.0 }
    }

    /// 세 점(시작·통과·끝)을 지나는 호.
    pub fn arc_through(a: Vec2, mid: Vec2, b: Vec2) -> Result<Self> {
        let (u, v) = (mid - a, b - a);
        let den = 2.0 * crate::geom::cross(u, v);
        if den.abs() <= 1e-9 * u.length() * v.length() || den == 0.0 {
            return Err(CadError::geometry("세 점이 한 직선 위에 있어 호를 만들 수 없습니다"));
        }
        let center = a + left(u * v.length_squared() - v * u.length_squared()) / den;
        let radius = center.distance(a);
        // den > 0 이면 a→mid→b 가 반시계다.
        let (s, e) = if den > 0.0 { (a, b) } else { (b, a) };
        let start = (s - center).to_angle();
        let sweep = crate::geom::norm_angle((e - center).to_angle() - start);
        Ok(Self::Arc { center, radius, start, sweep })
    }

    pub fn from_seg(seg: &Seg) -> Self {
        match *seg {
            Seg::Line { a, b } => Self::Line { a, b },
            Seg::Arc { center, radius, sweep, .. } if sweep.abs() >= std::f64::consts::TAU - 1e-12 => {
                Self::Circle { center, radius }
            }
            Seg::Arc { center, radius, start, sweep } => {
                let start = if sweep < 0.0 { start + sweep } else { start };
                Self::Arc { center, radius, start, sweep: sweep.abs() }
            }
        }
    }

    /// 연속한 조각을 폴리선으로 묶는다.
    pub fn from_path(segs: &[Seg], closed: bool) -> Self {
        let mut vertices: Vec<_> = segs.iter().map(|s| PolyVertex { point: s.start(), bulge: s.bulge() }).collect();
        if !closed && let Some(last) = segs.last() {
            vertices.push(PolyVertex { point: last.end(), bulge: 0.0 });
        }
        Self::Polyline { vertices, closed }
    }

    pub fn rect_corners(center: Vec2, width: f64, height: f64, rotation: f64) -> [Vec2; 4] {
        let u = unit(rotation);
        let (x, y) = (u * width * 0.5, left(u) * height * 0.5);
        [center - x - y, center + x - y, center + x + y, center - x + y]
    }

    /// 히트 테스트·스냅·렌더가 공유하는 조각 분해. 문자는 상자 외곽을 반환한다.
    pub fn segments(&self) -> Vec<Seg> {
        match self {
            Self::Line { a, b } => vec![Seg::line(*a, *b)],
            Self::Circle { center, radius } => vec![Seg::circle(*center, *radius)],
            Self::Arc { center, radius, start, sweep } => {
                vec![Seg::Arc { center: *center, radius: *radius, start: *start, sweep: *sweep }]
            }
            Self::Polyline { vertices, closed } => {
                let n = vertices.len();
                let count = if *closed { n } else { n.saturating_sub(1) };
                (0..count)
                    .map(|i| {
                        let v = vertices[i];
                        Seg::from_bulge(v.point, vertices[(i + 1) % n].point, v.bulge)
                    })
                    .collect()
            }
            Self::Rectangle { center, width, height, rotation } => {
                let c = Self::rect_corners(*center, *width, *height, *rotation);
                (0..4).map(|i| Seg::line(c[i], c[(i + 1) % 4])).collect()
            }
            Self::Dimension { dimension, .. } => match *dimension {
                DimensionKind::Linear { a, b, offset } => {
                    let n = left((b - a).normalize_or_zero()) * offset;
                    vec![Seg::line(a + n, b + n), Seg::line(a, a + n), Seg::line(b, b + n)]
                }
                DimensionKind::Radius { center, edge } => vec![Seg::line(center, edge)],
                DimensionKind::Angular { vertex, radius, start, sweep } => {
                    vec![Seg::Arc { center: vertex, radius, start, sweep }]
                }
                DimensionKind::Leader { tip, elbow } => vec![Seg::line(tip, elbow)],
            },
            Self::Text { position, height, rotation, content } => {
                let (w, below) = (text_width(content, *height), text_descent(content, *height));
                let center = *position + unit(*rotation) * w * 0.5 + left(unit(*rotation)) * (height - below) * 0.5;
                Self::Rectangle { center, width: w, height: height + below, rotation: *rotation }.segments()
            }
        }
    }

    /// 닫힌 윤곽을 이루는 형상인지.
    pub fn is_closed(&self) -> bool {
        matches!(self, Self::Circle { .. } | Self::Rectangle { .. } | Self::Polyline { closed: true, .. })
    }

    /// 닫았을 때 면적을 가질 수 있는 폴리선인지. 정점이 둘이면 호가 하나는 있어야 한다.
    pub fn can_close(&self) -> bool {
        let Self::Polyline { vertices, .. } = self else { return false };
        vertices.len() >= 3 || (vertices.len() == 2 && vertices.iter().any(|v| v.bulge.abs() > 1e-12))
    }

    pub fn is_annotation(&self) -> bool {
        matches!(self, Self::Dimension { .. } | Self::Text { .. })
    }

    pub fn bbox(&self) -> Aabb {
        self.segments().iter().fold(Aabb::EMPTY, |b, s| b.union(s.bbox()))
    }

    pub fn distance(&self, p: Vec2) -> f64 {
        if let Self::Text { position, height, rotation, content } = self {
            let u = unit(*rotation);
            let d = p - *position;
            let local = Vec2::new(d.dot(u), d.dot(left(u)));
            let min = Vec2::new(0.0, -text_descent(content, *height));
            let max = Vec2::new(text_width(content, *height), *height);
            return (local - local.clamp(min, max)).length();
        }
        self.segments().iter().map(|s| s.distance(p)).fold(f64::INFINITY, f64::min)
    }

    /// 치수에 표시할 문자열.
    pub fn dimension_label(&self) -> Option<String> {
        let Self::Dimension { dimension, text } = self else { return None };
        if let Some(t) = text {
            return Some(t.clone());
        }
        Some(match *dimension {
            DimensionKind::Linear { a, b, .. } => format!("{:.2}", a.distance(b)),
            DimensionKind::Radius { center, edge } => format!("R{:.2}", center.distance(edge)),
            DimensionKind::Angular { sweep, .. } => format!("{:.2}°", sweep.to_degrees()),
            DimensionKind::Leader { .. } => String::new(),
        })
    }

    pub fn transform(&self, m: &Similarity) -> Self {
        match self {
            Self::Line { a, b } => Self::Line { a: m.point(*a), b: m.point(*b) },
            Self::Circle { center, radius } => Self::Circle { center: m.point(*center), radius: radius * m.factor() },
            Self::Arc { .. } => Self::from_seg(&self.segments()[0].transform(m)),
            Self::Polyline { vertices, closed } => Self::Polyline {
                vertices: vertices
                    .iter()
                    .map(|v| PolyVertex { point: m.point(v.point), bulge: if m.flips() { -v.bulge } else { v.bulge } })
                    .collect(),
                closed: *closed,
            },
            Self::Rectangle { center, width, height, rotation } => Self::Rectangle {
                center: m.point(*center),
                width: width * m.factor(),
                height: height * m.factor(),
                rotation: m.angle(*rotation),
            },
            Self::Dimension { dimension, text } => Self::Dimension {
                dimension: match *dimension {
                    DimensionKind::Linear { a, b, offset } => DimensionKind::Linear {
                        a: m.point(a),
                        b: m.point(b),
                        offset: offset * m.factor() * if m.flips() { -1.0 } else { 1.0 },
                    },
                    DimensionKind::Radius { center, edge } => {
                        DimensionKind::Radius { center: m.point(center), edge: m.point(edge) }
                    }
                    DimensionKind::Angular { vertex, radius, start, sweep } => {
                        let start = if m.flips() { start + sweep } else { start };
                        DimensionKind::Angular {
                            vertex: m.point(vertex),
                            radius: radius * m.factor(),
                            start: m.angle(start),
                            sweep,
                        }
                    }
                    DimensionKind::Leader { tip, elbow } => {
                        DimensionKind::Leader { tip: m.point(tip), elbow: m.point(elbow) }
                    }
                },
                text: text.clone(),
            },
            Self::Text { position, height, rotation, content } => {
                let u = unit(*rotation);
                let (start, dir) = if !m.flips() {
                    (*position, m.vector(u))
                } else if m.vector(-u).dot(u) >= -1e-9 {
                    // 반사해도 글자는 뒤집지 않는다. 반사된 상자 안에서 원래 읽던 방향에 가까운 쪽으로 다시 놓는다.
                    (*position + u * text_width(content, *height), m.vector(-u))
                } else {
                    (*position + left(u) * (height - text_descent(content, *height)), m.vector(u))
                };
                Self::Text {
                    position: m.point(start),
                    height: height * m.factor(),
                    rotation: dir.to_angle(),
                    content: content.clone(),
                }
            }
        }
    }

    /// 유한성·퇴화 검사. 커밋과 파일 로드의 공통 관문이다.
    pub fn validate(&self) -> Result<()> {
        const LIMIT: f64 = 1e9;
        let pt = |p: Vec2| p.is_finite() && p.abs().max_element() <= LIMIT;
        let positive = |v: f64| v.is_finite() && v > EPS && v <= LIMIT;
        let sweep_ok = |s: f64| s.is_finite() && s > 1e-9 && s <= std::f64::consts::TAU + 1e-9;
        let ok = match self {
            Self::Line { a, b } => pt(*a) && pt(*b) && a.distance(*b) > EPS,
            Self::Circle { center, radius } => pt(*center) && positive(*radius),
            Self::Arc { center, radius, start, sweep } => {
                pt(*center) && positive(*radius) && start.is_finite() && sweep_ok(*sweep)
            }
            Self::Polyline { vertices, closed } => {
                // 두 정점의 닫힌 폴리선은 bulge가 있을 때만 면적을 가진다.
                let min = if *closed && vertices.iter().all(|v| v.bulge == 0.0) { 3 } else { 2 };
                vertices.len() >= min
                    && vertices.iter().all(|v| pt(v.point) && v.bulge.is_finite() && v.bulge.abs() <= 1e6)
                    && self.segments().iter().all(|s| s.length() > EPS)
            }
            Self::Rectangle { center, width, height, rotation } => {
                pt(*center) && positive(*width) && positive(*height) && rotation.is_finite()
            }
            Self::Dimension { dimension, .. } => match *dimension {
                DimensionKind::Linear { a, b, offset } => pt(a) && pt(b) && offset.is_finite() && a.distance(b) > EPS,
                DimensionKind::Radius { center: a, edge: b } | DimensionKind::Leader { tip: a, elbow: b } => {
                    pt(a) && pt(b) && a.distance(b) > EPS
                }
                DimensionKind::Angular { vertex, radius, start, sweep } => {
                    pt(vertex) && positive(radius) && start.is_finite() && sweep_ok(sweep)
                }
            },
            Self::Text { position, height, rotation, content } => {
                pt(*position) && positive(*height) && rotation.is_finite() && !content.is_empty()
            }
        };
        if ok { Ok(()) } else { Err(CadError::geometry("크기가 0이거나 유효하지 않은 형상입니다")) }
    }
}

/// 글자 높이에 대한 줄 간격(기준선 사이 거리)의 비율.
pub const TEXT_LINE_SPACING: f64 = 1.3;

/// 가장 긴 줄의 폭 추정. 한글 등 전각 문자는 높이와 같은 폭으로 본다.
pub fn text_width(content: &str, height: f64) -> f64 {
    let line = |l: &str| l.chars().map(|c| if (c as u32) < 0x1100 { 0.6 } else { 1.0 }).sum::<f64>();
    content.split('\n').map(line).fold(0.0, f64::max) * height
}

/// 첫 줄 기준선에서 마지막 줄 기준선까지 내려간 거리.
pub fn text_descent(content: &str, height: f64) -> f64 {
    content.matches('\n').count() as f64 * TEXT_LINE_SPACING * height
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn arc_through_three_points() {
        for (a, m, b) in [(Vec2::X, Vec2::Y, -Vec2::X), (-Vec2::X, Vec2::Y, Vec2::X)] {
            let g = Geometry::arc_through(a, m, b).unwrap();
            let Geometry::Arc { center, radius, sweep, .. } = g else { panic!() };
            assert!(center.length() < 1e-12 && (radius - 1.0).abs() < 1e-12);
            assert!((sweep - PI).abs() < 1e-9);
            assert!(g.distance(m) < 1e-9);
        }
        assert!(Geometry::arc_through(Vec2::ZERO, Vec2::X, Vec2::X * 2.0).is_err());
    }

    #[test]
    fn transforms_preserve_shape() {
        let m = Similarity::mirror(Vec2::ZERO, Vec2::new(1.0, 1.0)).unwrap();
        let shapes = [
            Geometry::Arc { center: Vec2::new(3.0, 1.0), radius: 2.0, start: 0.3, sweep: 1.2 },
            Geometry::Rectangle { center: Vec2::new(3.0, 1.0), width: 4.0, height: 2.0, rotation: 0.4 },
            Geometry::Polyline {
                vertices: vec![
                    PolyVertex::new(0.0, 0.0, 0.5),
                    PolyVertex::new(4.0, 1.0, 0.0),
                    PolyVertex::new(5.0, 5.0, 0.0),
                ],
                closed: true,
            },
        ];
        for g in shapes {
            let t = g.transform(&m);
            for s in g.segments() {
                for i in 0..=4 {
                    assert!(t.distance(m.point(s.point_at(i as f64 / 4.0))) < 1e-9, "{g:?}");
                }
            }
        }
    }

    /// 여러 줄 문자는 반사해도 반사된 상자를 그대로 차지하고 뒤집히지 않으며, 두 번 반사하면 원래대로다.
    #[test]
    fn mirrored_text_stays_readable_in_place() {
        let text = |rotation| Geometry::Text {
            position: Vec2::new(5.0, 7.0),
            height: 2.0,
            rotation,
            content: "첫째 줄\n둘째".into(),
        };
        let g = text(0.0);
        assert!((g.bbox().min.y - (7.0 - 2.6)).abs() < 1e-9 && (g.bbox().max.y - 9.0).abs() < 1e-9);
        assert_eq!(g.distance(Vec2::new(5.5, 5.0)), 0.0, "둘째 줄도 선택할 수 있다");
        for axis in [Vec2::X, Vec2::Y, Vec2::new(1.0, 1.0), Vec2::new(3.0, -1.0)] {
            let m = Similarity::mirror(Vec2::new(2.0, 0.0), Vec2::new(2.0, 0.0) + axis).unwrap();
            for rotation in [0.0, 0.7, PI / 2.0] {
                let g = text(rotation);
                let t = g.transform(&m);
                let expected = Aabb::from_points(g.segments().iter().map(|s| m.point(s.start())));
                assert!(t.bbox().min.distance(expected.min) < 1e-9 && t.bbox().max.distance(expected.max) < 1e-9);
                let Geometry::Text { position, rotation: r, .. } = t.transform(&m) else { panic!() };
                assert!(position.distance(Vec2::new(5.0, 7.0)) < 1e-9 && unit(r).distance(unit(rotation)) < 1e-9);
                let Geometry::Text { rotation: r, .. } = t else { panic!() };
                assert!(unit(r).dot(unit(rotation)) > -1e-9, "거꾸로 읽히면 안 된다");
            }
        }
    }

    #[test]
    fn rejects_degenerate() {
        assert!(Geometry::Line { a: Vec2::ONE, b: Vec2::ONE }.validate().is_err());
        assert!(Geometry::Circle { center: Vec2::ZERO, radius: -1.0 }.validate().is_err());
        assert!(Geometry::Circle { center: Vec2::NAN, radius: 1.0 }.validate().is_err());
    }
}
