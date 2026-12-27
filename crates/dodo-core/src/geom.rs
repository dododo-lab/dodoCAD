//! 선분·호 기반의 해석적 2D 기하.

use crate::Vec2;
use std::f64::consts::{PI, TAU};

/// 점 일치 판정 허용치(mm).
pub const EPS: f64 = 1e-7;

pub fn cross(a: Vec2, b: Vec2) -> f64 {
    a.x * b.y - a.y * b.x
}
pub fn left(v: Vec2) -> Vec2 {
    Vec2::new(-v.y, v.x)
}
pub fn unit(angle: f64) -> Vec2 {
    Vec2::new(angle.cos(), angle.sin())
}
/// 각도를 `[0, 2π)`로 정규화한다.
pub fn norm_angle(a: f64) -> f64 {
    let r = a.rem_euclid(TAU);
    if r >= TAU { 0.0 } else { r }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: Vec2,
    pub max: Vec2,
}

impl Aabb {
    pub const EMPTY: Self = Self { min: Vec2::INFINITY, max: Vec2::NEG_INFINITY };

    pub fn from_points(points: impl IntoIterator<Item = Vec2>) -> Self {
        points.into_iter().fold(Self::EMPTY, |b, p| b.include(p))
    }
    pub fn around(center: Vec2, radius: f64) -> Self {
        Self { min: center - Vec2::splat(radius), max: center + Vec2::splat(radius) }
    }
    pub fn include(self, p: Vec2) -> Self {
        Self { min: self.min.min(p), max: self.max.max(p) }
    }
    pub fn union(self, o: Self) -> Self {
        Self { min: self.min.min(o.min), max: self.max.max(o.max) }
    }
    pub fn inflate(self, d: f64) -> Self {
        Self { min: self.min - Vec2::splat(d), max: self.max + Vec2::splat(d) }
    }
    pub fn is_empty(self) -> bool {
        !(self.min.x <= self.max.x && self.min.y <= self.max.y)
    }
    pub fn center(self) -> Vec2 {
        (self.min + self.max) * 0.5
    }
    pub fn size(self) -> Vec2 {
        self.max - self.min
    }
    pub fn contains(self, p: Vec2) -> bool {
        p.cmpge(self.min).all() && p.cmple(self.max).all()
    }
    pub fn contains_box(self, o: Self) -> bool {
        !o.is_empty() && self.contains(o.min) && self.contains(o.max)
    }
    pub fn intersects(self, o: Self) -> bool {
        self.min.cmple(o.max).all() && o.min.cmple(self.max).all()
    }
    pub fn edges(self) -> [Seg; 4] {
        let (a, c) = (self.min, self.max);
        let (b, d) = (Vec2::new(c.x, a.y), Vec2::new(a.x, c.y));
        [Seg::line(a, b), Seg::line(b, c), Seg::line(c, d), Seg::line(d, a)]
    }
}

/// 닮음 변환(회전·이동·균일 배율·반사).
#[derive(Debug, Clone, Copy)]
pub struct Similarity {
    pub x_axis: Vec2,
    pub y_axis: Vec2,
    pub offset: Vec2,
}

impl Similarity {
    pub fn translation(d: Vec2) -> Self {
        Self { x_axis: Vec2::X, y_axis: Vec2::Y, offset: d }
    }
    pub fn rotation(center: Vec2, angle: f64) -> Self {
        let x = unit(angle);
        Self::about(center, x, left(x))
    }
    pub fn scale(center: Vec2, factor: f64) -> Self {
        Self::about(center, Vec2::X * factor, Vec2::Y * factor)
    }
    /// 직선 `a→b`에 대한 반사. 두 점이 같으면 `None`.
    pub fn mirror(a: Vec2, b: Vec2) -> Option<Self> {
        let d = (b - a).try_normalize()?;
        let x = Vec2::new(2.0 * d.x * d.x - 1.0, 2.0 * d.x * d.y);
        Some(Self::about(a, x, Vec2::new(x.y, -x.x)))
    }
    fn about(center: Vec2, x_axis: Vec2, y_axis: Vec2) -> Self {
        let offset = center - x_axis * center.x - y_axis * center.y;
        Self { x_axis, y_axis, offset }
    }
    pub fn vector(&self, v: Vec2) -> Vec2 {
        self.x_axis * v.x + self.y_axis * v.y
    }
    pub fn point(&self, p: Vec2) -> Vec2 {
        self.vector(p) + self.offset
    }
    pub fn factor(&self) -> f64 {
        self.x_axis.length()
    }
    pub fn flips(&self) -> bool {
        cross(self.x_axis, self.y_axis) < 0.0
    }
    pub fn angle(&self, a: f64) -> f64 {
        self.vector(unit(a)).to_angle()
    }
}

/// 경로를 이루는 기본 조각. 호의 `sweep` 부호는 진행 방향(양수 = 반시계)이다.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seg {
    Line { a: Vec2, b: Vec2 },
    Arc { center: Vec2, radius: f64, start: f64, sweep: f64 },
}

impl Seg {
    pub fn line(a: Vec2, b: Vec2) -> Self {
        Self::Line { a, b }
    }
    pub fn circle(center: Vec2, radius: f64) -> Self {
        Self::Arc { center, radius, start: 0.0, sweep: TAU }
    }
    /// DXF bulge(= tan(중심각/4)) 표현을 조각으로 바꾼다.
    pub fn from_bulge(a: Vec2, b: Vec2, bulge: f64) -> Self {
        let chord = b - a;
        let len = chord.length();
        if bulge.abs() < 1e-12 || len < EPS {
            return Self::line(a, b);
        }
        let sweep = 4.0 * bulge.atan();
        let radius = len * (1.0 + bulge * bulge) / (4.0 * bulge.abs());
        let center = (a + b) * 0.5 + left(chord) * ((1.0 - bulge * bulge) / (4.0 * bulge));
        Self::Arc { center, radius, start: (a - center).to_angle(), sweep }
    }
    pub fn bulge(&self) -> f64 {
        match *self {
            Self::Line { .. } => 0.0,
            Self::Arc { sweep, .. } => (sweep / 4.0).tan(),
        }
    }
    pub fn point_at(&self, t: f64) -> Vec2 {
        match *self {
            Self::Line { a, b } => a.lerp(b, t),
            Self::Arc { center, radius, start, sweep } => center + unit(start + sweep * t) * radius,
        }
    }
    pub fn start(&self) -> Vec2 {
        match *self {
            Self::Line { a, .. } => a,
            _ => self.point_at(0.0),
        }
    }
    pub fn end(&self) -> Vec2 {
        match *self {
            Self::Line { b, .. } => b,
            _ => self.point_at(1.0),
        }
    }
    pub fn length(&self) -> f64 {
        match *self {
            Self::Line { a, b } => a.distance(b),
            Self::Arc { radius, sweep, .. } => radius * sweep.abs(),
        }
    }
    /// 진행 방향 단위 접선.
    pub fn tangent_at(&self, t: f64) -> Vec2 {
        match *self {
            Self::Line { a, b } => (b - a).normalize_or_zero(),
            Self::Arc { start, sweep, .. } => left(unit(start + sweep * t)) * sweep.signum(),
        }
    }
    pub fn reversed(&self) -> Self {
        match *self {
            Self::Line { a, b } => Self::line(b, a),
            Self::Arc { center, radius, start, sweep } => {
                Self::Arc { center, radius, start: start + sweep, sweep: -sweep }
            }
        }
    }
    /// 매개변수 구간 `[t0, t1]`만 남긴다.
    pub fn sub(&self, t0: f64, t1: f64) -> Self {
        match *self {
            Self::Line { .. } => Self::line(self.point_at(t0), self.point_at(t1)),
            Self::Arc { center, radius, start, sweep } => {
                Self::Arc { center, radius, start: start + sweep * t0, sweep: sweep * (t1 - t0) }
            }
        }
    }
    /// 각도가 호 범위 안이면 매개변수를 반환한다. 끝점은 `EPS` 거리까지 허용한다.
    pub fn arc_param(radius: f64, start: f64, sweep: f64, angle: f64) -> Option<f64> {
        let tol = (EPS / radius.max(EPS)).min(0.1);
        let d = norm_angle((angle - start) * sweep.signum());
        let span = sweep.abs();
        if d <= span + tol {
            Some((d / span).min(1.0))
        } else if d >= TAU - tol {
            Some(0.0)
        } else {
            None
        }
    }
    pub fn bbox(&self) -> Aabb {
        let mut b = Aabb::from_points([self.start(), self.end()]);
        if let Self::Arc { center, radius, start, sweep } = *self {
            for (i, d) in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y].into_iter().enumerate() {
                if Self::arc_param(radius, start, sweep, i as f64 * PI / 2.0).is_some() {
                    b = b.include(center + d * radius);
                }
            }
        }
        b
    }
    /// `p`에서 가장 가까운 점의 매개변수.
    pub fn closest_param(&self, p: Vec2) -> f64 {
        match *self {
            Self::Line { a, b } => {
                let d = b - a;
                let l = d.length_squared();
                if l <= f64::MIN_POSITIVE { 0.0 } else { ((p - a).dot(d) / l).clamp(0.0, 1.0) }
            }
            Self::Arc { center, radius, start, sweep } => {
                Self::arc_param(radius, start, sweep, (p - center).to_angle()).unwrap_or_else(|| {
                    if p.distance_squared(self.start()) <= p.distance_squared(self.end()) { 0.0 } else { 1.0 }
                })
            }
        }
    }
    pub fn distance(&self, p: Vec2) -> f64 {
        self.point_at(self.closest_param(p)).distance(p)
    }
    /// 두 조각의 유효 구간 교차점. 겹친 동일 직선·동심 동일 원은 교차점으로 보지 않는다.
    pub fn intersect(&self, other: &Self) -> Vec<Vec2> {
        let mut points = self.support_intersect(other);
        points.retain(|&p| self.distance(p) <= EPS && other.distance(p) <= EPS);
        points
    }
    /// 직선은 무한 직선, 호는 전체 원으로 연장했을 때의 교차점.
    pub fn support_intersect(&self, other: &Self) -> Vec<Vec2> {
        match (*self, *other) {
            (Self::Line { a, b }, Self::Line { a: c, b: d }) => {
                let (r, s) = (b - a, d - c);
                let den = cross(r, s);
                if den.abs() <= 1e-12 * r.length() * s.length() || den == 0.0 {
                    return vec![];
                }
                vec![a + r * (cross(c - a, s) / den)]
            }
            (Self::Line { a, b }, Self::Arc { center, radius, .. })
            | (Self::Arc { center, radius, .. }, Self::Line { a, b }) => {
                let Some(d) = (b - a).try_normalize() else { return vec![] };
                let foot = a + d * (center - a).dot(d);
                let h2 = radius * radius - foot.distance_squared(center);
                // 접점은 반올림 때문에 음수가 되기 쉬우므로 상대 허용치를 둔다.
                if h2.abs() <= 1e-10 * radius * radius {
                    vec![foot]
                } else if h2 < 0.0 {
                    vec![]
                } else {
                    vec![foot - d * h2.sqrt(), foot + d * h2.sqrt()]
                }
            }
            (Self::Arc { center: c0, radius: r0, .. }, Self::Arc { center: c1, radius: r1, .. }) => {
                let v = c1 - c0;
                let dist = v.length();
                if dist < EPS {
                    return vec![];
                }
                let x = (dist * dist + r0 * r0 - r1 * r1) / (2.0 * dist);
                let h2 = r0 * r0 - x * x;
                let base = c0 + v / dist * x;
                if h2.abs() <= 1e-10 * r0 * r0 {
                    vec![base]
                } else if h2 < 0.0 {
                    vec![]
                } else {
                    let n = left(v / dist) * h2.sqrt();
                    vec![base + n, base - n]
                }
            }
        }
    }
    pub fn transform(&self, m: &Similarity) -> Self {
        match *self {
            Self::Line { a, b } => Self::line(m.point(a), m.point(b)),
            Self::Arc { center, radius, start, sweep } => Self::Arc {
                center: m.point(center),
                radius: radius * m.factor(),
                start: m.angle(start),
                sweep: if m.flips() { -sweep } else { sweep },
            },
        }
    }
    /// 진행 방향 왼쪽으로 `d`만큼 평행 이동. 호 반지름이 사라지면 `None`.
    pub fn offset_left(&self, d: f64) -> Option<Self> {
        match *self {
            Self::Line { a, b } => {
                let n = left((b - a).try_normalize()?) * d;
                Some(Self::line(a + n, b + n))
            }
            Self::Arc { center, radius, start, sweep } => {
                let r = radius - d * sweep.signum();
                (r > EPS).then_some(Self::Arc { center, radius: r, start, sweep })
            }
        }
    }
    /// 현 오차 `tolerance` 이하가 되는 분할 수.
    pub fn divisions(&self, tolerance: f64) -> usize {
        match *self {
            Self::Line { .. } => 1,
            Self::Arc { radius, sweep, .. } => {
                let ratio = (1.0 - tolerance / radius).clamp(-1.0, 1.0);
                let step = (2.0 * ratio.acos()).clamp(TAU / 2048.0, PI / 6.0);
                ((sweep.abs() / step).ceil() as usize).max(1)
            }
        }
    }
    /// 시작점을 제외하고 평탄화한 점을 덧붙인다.
    pub fn flatten_into(&self, tolerance: f64, out: &mut Vec<Vec2>) {
        let n = self.divisions(tolerance);
        out.extend((1..n).map(|i| self.point_at(i as f64 / n as f64)));
        out.push(self.end());
    }
}

/// 점열이 이루는 닫힌 다각형의 부호 있는 면적(반시계 = 양수).
pub fn signed_area(points: &[Vec2]) -> f64 {
    let Some(&origin) = points.first() else { return 0.0 };
    points.windows(2).map(|w| cross(w[0] - origin, w[1] - origin)).sum::<f64>() * 0.5
}

/// 조각으로 이룬 닫힌 경로의 정확한 부호 있는 면적.
pub fn path_area(segs: &[Seg]) -> f64 {
    let Some(origin) = segs.first().map(Seg::start) else { return 0.0 };
    segs.iter()
        .map(|s| {
            let chord = cross(s.start() - origin, s.end() - origin) * 0.5;
            match *s {
                Seg::Line { .. } => chord,
                Seg::Arc { radius, sweep, .. } => chord + radius * radius * (sweep - sweep.sin()) * 0.5,
            }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec2, b: Vec2) {
        assert!(a.distance(b) < 1e-9, "{a} != {b}");
    }

    #[test]
    fn bulge_semicircle() {
        let s = Seg::from_bulge(Vec2::new(24.0, -11.0), Vec2::new(24.0, 11.0), 1.0);
        close(s.point_at(0.5), Vec2::new(35.0, 0.0));
        assert!((s.length() - PI * 11.0).abs() < 1e-9);
        assert!((s.bulge() - 1.0).abs() < 1e-12);
        let cw = Seg::from_bulge(Vec2::new(24.0, -11.0), Vec2::new(24.0, 11.0), -1.0);
        close(cw.point_at(0.5), Vec2::new(13.0, 0.0));
    }

    #[test]
    fn arc_bbox_and_distance() {
        let s = Seg::Arc { center: Vec2::ZERO, radius: 10.0, start: -PI / 4.0, sweep: PI / 2.0 };
        let b = s.bbox();
        assert!((b.max.x - 10.0).abs() < 1e-12 && b.min.x > 7.0);
        assert!((s.distance(Vec2::new(12.0, 0.0)) - 2.0).abs() < 1e-12);
        assert!((s.distance(Vec2::new(-10.0, 0.0)) - Vec2::new(-10.0, 0.0).distance(s.end())).abs() < 1e-9);
    }

    #[test]
    fn intersections_respect_extent() {
        let h = Seg::line(Vec2::new(-5.0, 0.0), Vec2::new(5.0, 0.0));
        let v = Seg::line(Vec2::new(0.0, 1.0), Vec2::new(0.0, 5.0));
        assert!(h.intersect(&v).is_empty());
        assert_eq!(h.support_intersect(&v).len(), 1);
        let c = Seg::circle(Vec2::ZERO, 3.0);
        assert_eq!(h.intersect(&c).len(), 2);
        let tangent = Seg::line(Vec2::new(-5.0, 3.0), Vec2::new(5.0, 3.0));
        assert_eq!(tangent.intersect(&c).len(), 1);
        assert_eq!(c.intersect(&Seg::circle(Vec2::new(4.0, 0.0), 3.0)).len(), 2);
    }

    #[test]
    fn mirror_is_involution() {
        let m = Similarity::mirror(Vec2::new(1.0, 2.0), Vec2::new(4.0, -3.0)).unwrap();
        let p = Vec2::new(7.5, -2.25);
        close(m.point(m.point(p)), p);
        close(m.point(Vec2::new(4.0, -3.0)), Vec2::new(4.0, -3.0));
        assert!(m.flips());
    }

    #[test]
    fn exact_area_of_slot() {
        let p = [(-24.0, -11.0, 0.0), (24.0, -11.0, 1.0), (24.0, 11.0, 0.0), (-24.0, 11.0, 1.0)];
        let segs: Vec<_> = (0..4)
            .map(|i| {
                let (x, y, b) = p[i];
                let (u, v, _) = p[(i + 1) % 4];
                Seg::from_bulge(Vec2::new(x, y), Vec2::new(u, v), b)
            })
            .collect();
        assert!((path_area(&segs) - (48.0 * 22.0 + PI * 121.0)).abs() < 1e-9);
    }
}
