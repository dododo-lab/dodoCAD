//! 타원·스플라인 평가와 일반 아핀 변환. 근사 오차는 최종 좌표(mm)에서 검사한다.

use crate::geom::{EPS, Seg, Similarity, left, unit};
use crate::{Geometry, PolyVertex, Vec2};
use glam::DAffine2;
use std::f64::consts::TAU;

/// 곡선을 폴리선으로 바꿀 때의 최대 현 오차(mm). 돌출 메시의 평탄화 허용치와 같다.
pub const TOLERANCE: f64 = 0.01;
/// 끝점을 같은 점으로 보는 거리(mm). 돌출 윤곽의 연결 허용치와 같다.
const CLOSE: f64 = 1e-5;
/// 처음 나눈 구간 하나를 더 쪼개는 최대 단계.
const MAX_DEPTH: u32 = 14;
const MAX_DEGREE: usize = 25;

/// 회전·이동·균일 배율·반사뿐이면 해석적 형상을 유지할 수 있는 닮음 변환으로 바꾼다.
pub fn similarity(m: &DAffine2) -> Option<Similarity> {
    let (x, y) = (m.matrix2.x_axis, m.matrix2.y_axis);
    let size = x.length().max(y.length());
    let ok = (x.length() - y.length()).abs() <= 1e-9 * size && x.dot(y).abs() <= 1e-9 * size * size;
    ok.then_some(Similarity { x_axis: x, y_axis: y, offset: m.translation })
}

fn refine(f: &dyn Fn(f64) -> Vec2, a: (f64, Vec2), b: (f64, Vec2), depth: u32, out: &mut Vec<Vec2>) {
    let at = |k: f64| a.0 + (b.0 - a.0) * k;
    let mid = f(at(0.5));
    let chord = Seg::line(a.1, b.1);
    let flat = [f(at(0.25)), mid, f(at(0.75))].iter().all(|&p| chord.distance(p) <= TOLERANCE);
    // 유한하지 않은 점은 나눠도 소용없다. 이후의 형상 검증이 걸러 낸다.
    if flat || depth == 0 || !mid.is_finite() {
        out.push(b.1);
        return;
    }
    refine(f, a, (at(0.5), mid), depth - 1, out);
    refine(f, (at(0.5), mid), b, depth - 1, out);
}

/// 매개변수 `ts`를 반드시 지나며 현 오차가 [`TOLERANCE`] 이하가 되도록 나눈다.
fn adaptive(f: impl Fn(f64) -> Vec2, ts: &[f64]) -> Vec<Vec2> {
    let Some(&first) = ts.first() else { return vec![] };
    let mut out = vec![f(first)];
    for w in ts.windows(2) {
        let start = out[out.len() - 1];
        refine(&f, (w[0], start), (w[1], f(w[1])), MAX_DEPTH, &mut out);
    }
    out
}

/// `center + major·cos t + minor·sin t`를 `start`부터 `sweep`만큼 지나는 점열.
pub fn ellipse(center: Vec2, major: Vec2, minor: Vec2, start: f64, sweep: f64, m: &DAffine2) -> Vec<Vec2> {
    let n = ((sweep.abs() / TAU * 16.0).ceil() as usize).max(2);
    let ts: Vec<f64> = (0..=n).map(|i| start + sweep * i as f64 / n as f64).collect();
    let mut points = adaptive(|t| m.transform_point2(center + major * t.cos() + minor * t.sin()), &ts);
    if sweep.abs() >= TAU - 1e-12 {
        let first = points[0];
        *points.last_mut().expect("점이 둘 이상이다") = first;
    }
    points
}

/// 시작·끝 매개변수의 진행량. 반올림된 2π는 완전한 타원으로 본다.
pub fn full_sweep(start: f64, end: f64) -> f64 {
    let sweep = crate::geom::norm_angle(end - start);
    if !(1e-5..=TAU - 1e-5).contains(&sweep) { TAU } else { sweep }
}

pub struct Spline {
    pub degree: usize,
    pub knots: Vec<f64>,
    pub control: Vec<Vec2>,
    /// 비어 있으면 모두 1이다.
    pub weights: Vec<f64>,
}

impl Spline {
    fn is_valid(&self) -> bool {
        let (p, n) = (self.degree, self.control.len());
        if !(1..=MAX_DEGREE).contains(&p) || n <= p || self.knots.len() != n + p + 1 {
            return false;
        }
        let ordered = self.knots.iter().all(|k| k.is_finite()) && self.knots.windows(2).all(|w| w[0] <= w[1]);
        let weights = self.weights.is_empty()
            || (self.weights.len() == n && self.weights.iter().all(|w| w.is_finite() && *w > 0.0));
        ordered
            && weights
            && self.control.iter().all(|c| c.is_finite())
            && self.knots[p] < self.knots[n]
            // 내부 매듭이 차수보다 많이 겹치면 곡선이 끊어진다.
            && (p + 1..n).all(|i| self.knots[i] < self.knots[i + p])
    }

    /// Cox–de Boor 점화식으로 `u`에서 0이 아닌 기저 함수만 계산해 평가한다.
    fn point(&self, u: f64) -> Vec2 {
        let (p, n, k) = (self.degree, self.control.len(), &self.knots);
        // u가 속한 구간 [k_s, k_{s+1}). 끝점은 길이가 있는 마지막 구간에 넣는다.
        let mut s = (k.partition_point(|&v| v <= u)).clamp(p + 1, n) - 1;
        while s > p && k[s] >= k[s + 1] {
            s -= 1;
        }
        let mut basis = [0.0; MAX_DEGREE + 1];
        basis[0] = 1.0;
        for d in 1..=p {
            let mut carry = 0.0;
            for r in 0..d {
                let (hi, lo) = (k[s + r + 1], k[s + 1 + r - d]);
                // 겹친 매듭의 0/0은 0으로 정의한다.
                let term = if hi > lo { basis[r] / (hi - lo) } else { 0.0 };
                basis[r] = carry + (hi - u) * term;
                carry = (u - lo) * term;
            }
            basis[d] = carry;
        }
        let (mut sum, mut total) = (Vec2::ZERO, 0.0);
        for (i, b) in basis[..=p].iter().enumerate() {
            let index = s - p + i;
            let w = b * self.weights.get(index).copied().unwrap_or(1.0);
            sum += self.control[index] * w;
            total += w;
        }
        sum / total
    }

    /// 적응형 점열. 차수·매듭·가중치가 맞지 않으면 `None`.
    pub fn flatten(&self, m: &DAffine2) -> Option<Vec<Vec2>> {
        if !self.is_valid() {
            return None;
        }
        let (p, n) = (self.degree, self.control.len());
        let mut ts = vec![self.knots[p]];
        for w in self.knots[p..=n].windows(2).filter(|w| w[0] < w[1]) {
            let parts = p.max(2);
            ts.extend((1..parts).map(|i| w[0] + (w[1] - w[0]) * i as f64 / parts as f64));
            ts.push(w[1]);
        }
        Some(adaptive(|u| m.transform_point2(self.point(u)), &ts))
    }
}

/// 겹친 점을 합친 폴리선. 양 끝이 같은 점이면 중복 끝점 없이 닫는다.
pub fn polyline(vertices: impl IntoIterator<Item = PolyVertex>, mut closed: bool) -> Geometry {
    let mut v: Vec<PolyVertex> = vec![];
    for p in vertices {
        match v.last_mut() {
            Some(l) if l.point.distance(p.point) <= EPS => l.bulge = p.bulge,
            _ => v.push(p),
        }
    }
    if v.len() > 2 && v[0].point.distance(v[v.len() - 1].point) <= EPS {
        v.pop();
        closed = true;
    }
    Geometry::Polyline { vertices: v, closed }
}

/// 점열을 폴리선으로 바꾼다. 반올림으로 조금 벌어진 양 끝은 닫힌 곡선으로 본다.
pub fn from_points(mut points: Vec<Vec2>) -> Geometry {
    if let [first, .., last] = points[..]
        && points.len() > 3
        && first.distance(last) <= CLOSE
    {
        *points.last_mut().expect("점이 있다") = first;
    }
    polyline(points.into_iter().map(|point| PolyVertex { point, bulge: 0.0 }), false)
}

/// 조각들을 변환해 시작점만 담은 정점으로 바꾼다. 닮음 변환이면 호를 bulge로 보존한다.
pub fn map_path(segs: &[Seg], m: &DAffine2) -> Vec<PolyVertex> {
    let sim = similarity(m);
    let mut out = vec![];
    for seg in segs {
        match (*seg, &sim) {
            (Seg::Line { a, .. }, _) => out.push(PolyVertex { point: m.transform_point2(a), bulge: 0.0 }),
            (Seg::Arc { sweep, .. }, Some(s)) => {
                // bulge는 온전한 원을 표현할 수 없으므로 반원 이하로 나눈다.
                let n = ((sweep.abs() / std::f64::consts::PI - 1e-9).ceil() as usize).max(1);
                out.extend((0..n).map(|i| {
                    let piece = seg.sub(i as f64 / n as f64, (i + 1) as f64 / n as f64).transform(s);
                    PolyVertex { point: piece.start(), bulge: piece.bulge() }
                }));
            }
            (Seg::Arc { center, radius, start, sweep }, None) => {
                let mut points = ellipse(center, Vec2::X * radius, Vec2::Y * radius, start, sweep, m);
                points.pop();
                out.extend(points.into_iter().map(|point| PolyVertex { point, bulge: 0.0 }));
            }
        }
    }
    out
}

/// 형상을 일반 아핀 변환한다. 비균일 배율의 원·호는 적응형 폴리선이 된다.
pub fn transform(g: &Geometry, m: &DAffine2) -> Geometry {
    if *m == DAffine2::IDENTITY {
        return g.clone();
    }
    if let Some(s) = similarity(m) {
        return g.transform(&s);
    }
    match g {
        Geometry::Line { a, b } => Geometry::Line { a: m.transform_point2(*a), b: m.transform_point2(*b) },
        Geometry::Text { position, rotation, .. } => {
            // 글자는 기울이거나 늘일 수 없으므로 방향과 높이만 따르는 가장 가까운 닮음 변환을 쓴다.
            let u = unit(*rotation);
            let along = m.transform_vector2(u);
            let det = m.matrix2.determinant();
            let k = det.abs() / along.length();
            let dir = along.normalize_or_zero() * k;
            let up = left(dir) * det.signum();
            let (x_axis, y_axis) = (dir * u.x - up * u.y, dir * u.y + up * u.x);
            let offset = m.transform_point2(*position) - x_axis * position.x - y_axis * position.y;
            g.transform(&Similarity { x_axis, y_axis, offset })
        }
        _ => {
            let segs = g.segments();
            let mut v = map_path(&segs, m);
            if !g.is_closed() {
                v.extend(segs.last().map(|s| PolyVertex { point: m.transform_point2(s.end()), bulge: 0.0 }));
            }
            polyline(v, g.is_closed())
        }
    }
}

/// 타원 중심에서 본 실제 각도를 타원 매개변수로 바꾼다.
pub fn angle_to_parameter(angle: f64, ratio: f64) -> f64 {
    let u = unit(angle);
    Vec2::new(u.x * ratio, u.y).to_angle()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64) -> Vec2 {
        Vec2::new(x, y)
    }

    /// 유리 2차 스플라인은 원을 정확히 표현하므로 기저 함수·가중치·끝점 처리를 한 번에 검사할 수 있다.
    #[test]
    fn rational_spline_is_a_circle() {
        let h = std::f64::consts::FRAC_1_SQRT_2;
        let s = Spline {
            degree: 2,
            knots: vec![0., 0., 0., 1., 1., 2., 2., 3., 3., 4., 4., 4.],
            control: [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1), (1, 0)]
                .map(|(x, y)| v(f64::from(x), f64::from(y)) * 50.0)
                .to_vec(),
            weights: vec![1., h, 1., h, 1., h, 1., h, 1.],
        };
        for i in 0..=40 {
            assert!((s.point(f64::from(i) / 10.0).length() - 50.0).abs() < 1e-9);
        }
        assert!(s.point(4.0).distance(v(50.0, 0.0)) < 1e-12, "마지막 점");
        let Geometry::Polyline { vertices, closed } = from_points(s.flatten(&DAffine2::IDENTITY).unwrap()) else {
            panic!()
        };
        assert!(closed && vertices.len() < 400);
    }

    /// 매듭 수·순서·과도한 중복을 거부한다.
    #[test]
    fn invalid_splines_are_rejected() {
        let make = |knots: &[f64]| Spline {
            degree: 2,
            knots: knots.to_vec(),
            control: vec![v(0., 0.), v(1., 2.), v(3., 2.), v(4., 0.), v(6., 0.)],
            weights: vec![],
        };
        assert!(make(&[0., 0., 0., 1., 2., 3., 3., 3.]).is_valid());
        assert!(make(&[0., 0., 0., 1., 1., 3., 3., 3.]).is_valid());
        for bad in [&[0., 0., 0., 1., 2., 3., 3.][..], &[0., 0., 0., 2., 1., 3., 3., 3.], &[1.; 8]] {
            assert!(!make(bad).is_valid(), "{bad:?}");
        }
        let mut s = make(&[0., 0., 0., 1., 2., 3., 3., 3.]);
        s.weights = vec![1., 1., 0., 1., 1.];
        assert!(!s.is_valid());
    }
}
