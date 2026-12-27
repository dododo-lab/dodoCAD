//! HATCH 경계 경로. `dxf` 크레이트가 읽지 않으므로 그룹 코드에서 직접 해석한다.

use super::curve::{self, Spline};
use crate::geom::{Seg, left, norm_angle};
use crate::{Geometry, PolyVertex, Vec2};
use glam::DAffine2;
use std::f64::consts::TAU;

/// 이웃한 경계 조각의 끝점을 이어진 것으로 보는 거리(mm).
const JOIN: f64 = 0.01;

/// (그룹 코드, 값) 쌍.
pub type Pair<'a> = (i32, &'a [u8]);

pub enum Edge {
    /// 선 또는 호.
    Seg(Seg),
    /// 각도는 라디안이며 `clockwise`이면 부호를 뒤집어 읽는다.
    Ellipse {
        center: Vec2,
        major: Vec2,
        ratio: f64,
        start: f64,
        end: f64,
        clockwise: bool,
    },
    Spline(Spline),
    Unknown,
}

pub enum Boundary {
    Polyline(Vec<PolyVertex>),
    Edges(Vec<Edge>),
}

pub struct Hatch {
    pub normal_z: f64,
    pub elevation: f64,
    pub boundaries: Vec<Boundary>,
    /// 선언된 경계를 끝까지 읽지 못했다.
    pub truncated: bool,
}

fn number(value: &[u8]) -> Option<f64> {
    std::str::from_utf8(value).ok()?.trim().parse().ok()
}

struct Reader<'a> {
    pairs: &'a [Pair<'a>],
}

impl<'a> Reader<'a> {
    fn peek(&self) -> Option<i32> {
        self.pairs.first().map(|p| p.0)
    }
    fn take_while(&mut self, keep: impl Fn(i32) -> bool) -> &'a [Pair<'a>] {
        let n = self.pairs.iter().position(|p| !keep(p.0)).unwrap_or(self.pairs.len());
        let (head, tail) = self.pairs.split_at(n);
        self.pairs = tail;
        head
    }
    fn next(&mut self) -> Option<f64> {
        let (first, tail) = self.pairs.split_first()?;
        self.pairs = tail;
        number(first.1)
    }
}

fn first(pairs: &[Pair], code: i32) -> Option<f64> {
    pairs.iter().find(|p| p.0 == code).and_then(|p| number(p.1))
}
fn all(pairs: &[Pair], code: i32) -> Vec<f64> {
    pairs.iter().filter(|p| p.0 == code).filter_map(|p| number(p.1)).collect()
}
fn point(pairs: &[Pair], code: i32) -> Option<Vec2> {
    Some(Vec2::new(first(pairs, code)?, first(pairs, code + 10)?))
}

impl Hatch {
    /// HATCH 엔티티의 모든 쌍을 해석한다. 경계 개수조차 읽을 수 없으면 `None`.
    pub fn parse(pairs: &[Pair]) -> Option<Self> {
        let mut r = Reader { pairs };
        let head = r.take_while(|c| c != 91);
        let count = r.next()?;
        let mut hatch = Self {
            normal_z: first(head, 230).unwrap_or(1.0),
            elevation: first(head, 30).unwrap_or(0.0),
            boundaries: vec![],
            truncated: false,
        };
        while (hatch.boundaries.len() as f64) < count {
            // 앞 경로의 원본 객체 참조(97, 330) 등은 건너뛴다.
            r.take_while(|c| c != 92);
            let boundary =
                r.next().and_then(|flags| if flags as i64 & 2 != 0 { polyline(&mut r) } else { edges(&mut r) });
            let Some(b) = boundary else {
                hatch.truncated = true;
                break;
            };
            hatch.boundaries.push(b);
        }
        Some(hatch)
    }

    /// 경계 경로마다 폴리선 윤곽을 만든다. 두 번째 값은 온전히 닫지 못한 경로 수다.
    pub fn contours(&self, m: &DAffine2) -> (Vec<Geometry>, usize) {
        let mut out = vec![];
        let mut broken = usize::from(self.truncated);
        for b in &self.boundaries {
            match b {
                Boundary::Polyline(vertices) => {
                    let g = curve::polyline(vertices.iter().copied(), true);
                    out.push(curve::transform(&g, m));
                }
                Boundary::Edges(edges) => {
                    let (chains, complete) = connect(edges, m);
                    out.extend(chains);
                    broken += usize::from(!complete);
                }
            }
        }
        (out, broken)
    }
}

fn polyline(r: &mut Reader) -> Option<Boundary> {
    // bulge 유무(72)와 닫힘 표시(73). 해치 경계는 항상 닫힌 영역이므로 쓰지 않는다.
    r.take_while(|c| matches!(c, 72 | 73));
    if r.peek() != Some(93) {
        return None;
    }
    let count = r.next()?;
    let mut vertices: Vec<PolyVertex> = vec![];
    for &(code, value) in r.take_while(|c| matches!(c, 10 | 20 | 42)) {
        let value = number(value)?;
        match (code, vertices.last_mut()) {
            (10, _) => vertices.push(PolyVertex::new(value, 0.0, 0.0)),
            (20, Some(v)) => v.point.y = value,
            (42, Some(v)) => v.bulge = value,
            _ => return None,
        }
    }
    (vertices.len() as f64 == count).then_some(Boundary::Polyline(vertices))
}

fn edges(r: &mut Reader) -> Option<Boundary> {
    r.take_while(|c| !matches!(c, 92 | 93 | 75 | 98));
    if r.peek() != Some(93) {
        return None;
    }
    let count = r.next()?;
    let mut edges = vec![];
    while (edges.len() as f64) < count {
        // 스플라인 맞춤점 등 쓰지 않는 값은 다음 조각까지 건너뛴다.
        r.take_while(|c| !matches!(c, 72 | 92 | 75 | 98));
        if r.peek() != Some(72) {
            return None;
        }
        let kind = r.next()?;
        let body = r.take_while(|c| !matches!(c, 72 | 92 | 97 | 75 | 98 | 330));
        edges.push(edge(kind as i64, body).unwrap_or(Edge::Unknown));
    }
    Some(Boundary::Edges(edges))
}

fn edge(kind: i64, p: &[Pair]) -> Option<Edge> {
    let clockwise = first(p, 73) == Some(0.0);
    Some(match kind {
        1 => Edge::Seg(Seg::line(point(p, 10)?, point(p, 11)?)),
        2 => {
            let (start, end) = (first(p, 50)?.to_radians(), first(p, 51)?.to_radians());
            // 시계 방향 호는 각도의 부호를 뒤집어 저장한다.
            let (start, sweep) = if clockwise {
                (-start, -curve::full_sweep(start, end))
            } else {
                (start, curve::full_sweep(start, end))
            };
            Edge::Seg(Seg::Arc { center: point(p, 10)?, radius: first(p, 40)?, start, sweep })
        }
        3 => Edge::Ellipse {
            center: point(p, 10)?,
            major: point(p, 11)?,
            ratio: first(p, 40)?,
            start: first(p, 50)?.to_radians(),
            end: first(p, 51)?.to_radians(),
            clockwise,
        },
        4 => {
            let (x, y) = (all(p, 10), all(p, 20));
            Edge::Spline(Spline {
                degree: first(p, 94)? as usize,
                knots: all(p, 40),
                control: x.into_iter().zip(y).map(|(x, y)| Vec2::new(x, y)).collect(),
                weights: all(p, 42),
            })
        }
        _ => return None,
    })
}

/// 변환을 마친 조각 하나. 마지막 정점은 끝점이며 bulge가 0이다.
#[derive(Clone)]
struct Piece(Vec<PolyVertex>);

impl Piece {
    fn from_points(points: Vec<Vec2>) -> Self {
        Self(points.into_iter().map(|point| PolyVertex { point, bulge: 0.0 }).collect())
    }
    fn start(&self) -> Vec2 {
        self.0[0].point
    }
    fn end(&self) -> Vec2 {
        self.0[self.0.len() - 1].point
    }
    fn reversed(&self) -> Self {
        let n = self.0.len();
        let bulge = |i: usize| if i + 1 < n { -self.0[n - 2 - i].bulge } else { 0.0 };
        Self((0..n).map(|i| PolyVertex { point: self.0[n - 1 - i].point, bulge: bulge(i) }).collect())
    }
    /// 다른 조각의 가까운 끝점까지의 거리.
    fn gap(&self, end: Vec2) -> f64 {
        self.start().distance(end).min(self.end().distance(end))
    }
}

/// 조각을 변환한다. 타원 각도는 프로그램마다 매개변수 또는 실제 각도로 저장하므로 두 해석을 모두 돌려준다.
fn pieces(e: &Edge, m: &DAffine2) -> Vec<Piece> {
    match e {
        Edge::Seg(s) => {
            let mut v = curve::map_path(std::slice::from_ref(s), m);
            v.push(PolyVertex { point: m.transform_point2(s.end()), bulge: 0.0 });
            vec![Piece(v)]
        }
        &Edge::Ellipse { center, major, ratio, start, end, clockwise } => {
            let sign = if clockwise { -1.0 } else { 1.0 };
            let minor = left(major) * ratio * sign;
            let sweep = curve::full_sweep(start, end);
            let make = |start, sweep| Piece::from_points(curve::ellipse(center, major, minor, start, sweep, m));
            let mut out = vec![make(start, sweep)];
            if sweep < TAU {
                let (a, b) = (curve::angle_to_parameter(start, ratio), curve::angle_to_parameter(end, ratio));
                out.push(make(a, norm_angle(b - a)));
            }
            out
        }
        Edge::Spline(s) => s.flatten(m).map(Piece::from_points).into_iter().collect(),
        Edge::Unknown => vec![],
    }
}

/// 조각을 순서대로 잇는다. 모두 한 윤곽으로 닫히면 두 번째 값이 참이고, 아니면 이어진 만큼의 열린 폴리선이다.
fn connect(edges: &[Edge], m: &DAffine2) -> (Vec<Geometry>, bool) {
    let options: Vec<Vec<Piece>> = edges.iter().map(|e| pieces(e, m)).collect();
    let finite = |p: &Piece| p.0.len() > 1 && p.0.iter().all(|v| v.point.is_finite());
    let mut complete = options.iter().all(|o| !o.is_empty() && o.iter().all(finite));
    let options: Vec<Vec<Piece>> = options.into_iter().filter(|o| !o.is_empty() && o.iter().all(finite)).collect();
    let n = options.len();
    let pick = |i: usize| {
        let score = |p: &Piece| {
            let near = |j: usize| p.gap(options[j][0].start()).min(p.gap(options[j][0].end()));
            near((i + n - 1) % n) + near((i + 1) % n)
        };
        let o = &options[i];
        if n == 1 || o.len() == 1 || score(&o[0]) <= 2.0 * JOIN {
            return o[0].clone();
        }
        o.iter().min_by(|a, b| score(a).total_cmp(&score(b))).expect("비어 있지 않다").clone()
    };
    let mut chains: Vec<Vec<Piece>> = vec![];
    for piece in (0..n).map(pick) {
        let Some(chain) = chains.last_mut() else {
            chains.push(vec![piece]);
            continue;
        };
        let end = chain[chain.len() - 1].end();
        if piece.gap(end) > JOIN && chain.len() == 1 && piece.gap(chain[0].start()) <= JOIN {
            // 첫 조각만 반대로 저장된 경우.
            chain[0] = chain[0].reversed();
        }
        let end = chain[chain.len() - 1].end();
        if piece.start().distance(end) <= JOIN {
            chain.push(piece);
        } else if piece.end().distance(end) <= JOIN {
            chain.push(piece.reversed());
        } else {
            chains.push(vec![piece]);
        }
    }
    complete &= chains.len() == 1;
    let out = chains
        .into_iter()
        .map(|chain| {
            let end = chain[chain.len() - 1].end();
            let closed = chain[0].start().distance(end) <= JOIN;
            complete &= closed;
            let mut v: Vec<PolyVertex> = chain.iter().flat_map(|p| &p.0[..p.0.len() - 1]).copied().collect();
            if !closed {
                v.push(PolyVertex { point: end, bulge: 0.0 });
            }
            curve::polyline(v, closed)
        })
        .collect();
    (out, complete)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reversed_piece_keeps_arc_shape() {
        let piece =
            Piece(vec![PolyVertex::new(0.0, 0.0, 1.0), PolyVertex::new(2.0, 0.0, 0.0), PolyVertex::new(5.0, 0.0, 0.0)]);
        let r = piece.reversed();
        assert_eq!(
            r.0,
            [PolyVertex::new(5.0, 0.0, -0.0), PolyVertex::new(2.0, 0.0, -1.0), PolyVertex::new(0.0, 0.0, 0.0)]
        );
        let (a, b) =
            (Seg::from_bulge(Vec2::ZERO, Vec2::X * 2.0, 1.0), Seg::from_bulge(Vec2::X * 2.0, Vec2::ZERO, -1.0));
        assert!(a.point_at(0.5).distance(b.point_at(0.5)) < 1e-12);
    }
}
