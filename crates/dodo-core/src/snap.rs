//! 객체 스냅과 Ortho/Polar 구속.

use crate::geom::{Aabb, EPS, Seg, unit};
use crate::{Document, EntityId, Geometry, Vec2};
use std::collections::BTreeSet;
use std::f64::consts::FRAC_PI_2;

/// 교차점을 구할 때 비교하는 조각 수의 상한. 극단적으로 밀집한 도면에서도 프레임 예산을 지킨다.
const MAX_INTERSECTION_PIECES: usize = 256;

/// 선언 순서가 화면 거리 동률일 때의 우선순위다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SnapKind {
    Endpoint,
    Midpoint,
    Center,
    Quadrant,
    Intersection,
    Perpendicular,
    Grid,
    Ortho,
    Polar,
}

impl SnapKind {
    pub const ALL: [Self; 9] = [
        Self::Endpoint,
        Self::Midpoint,
        Self::Center,
        Self::Quadrant,
        Self::Intersection,
        Self::Perpendicular,
        Self::Grid,
        Self::Ortho,
        Self::Polar,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Endpoint => "endpoint",
            Self::Midpoint => "midpoint",
            Self::Center => "center",
            Self::Quadrant => "quadrant",
            Self::Intersection => "intersection",
            Self::Perpendicular => "perpendicular",
            Self::Grid => "grid",
            Self::Ortho => "ortho",
            Self::Polar => "polar",
        }
    }
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.name() == name)
    }
}

#[derive(Debug, Clone)]
pub struct SnapSettings {
    enabled: BTreeSet<SnapKind>,
    /// Polar 증분(라디안).
    pub polar_step: f64,
}

impl Default for SnapSettings {
    fn default() -> Self {
        use SnapKind::*;
        Self {
            enabled: [Endpoint, Midpoint, Center, Quadrant, Intersection, Perpendicular].into(),
            polar_step: 15f64.to_radians(),
        }
    }
}

impl SnapSettings {
    pub fn none() -> Self {
        Self { enabled: BTreeSet::new(), ..Self::default() }
    }
    pub fn is_enabled(&self, kind: SnapKind) -> bool {
        self.enabled.contains(&kind)
    }
    pub fn enabled(&self) -> impl Iterator<Item = SnapKind> {
        self.enabled.iter().copied()
    }
    /// Ortho와 Polar는 상호 배타적이다.
    pub fn set(&mut self, kind: SnapKind, on: bool) {
        if !on {
            self.enabled.remove(&kind);
            return;
        }
        match kind {
            SnapKind::Ortho => self.enabled.remove(&SnapKind::Polar),
            SnapKind::Polar => self.enabled.remove(&SnapKind::Ortho),
            _ => false,
        };
        self.enabled.insert(kind);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapHit {
    pub kind: SnapKind,
    pub point: Vec2,
    /// 격자와 각도 구속은 대상이 없다.
    pub entity: Option<EntityId>,
}

#[derive(Debug, Clone, Copy)]
pub struct SnapQuery {
    /// 손가락 오프셋을 이미 적용한 월드 좌표.
    pub cursor: Vec2,
    /// 직전 확정점. Perpendicular와 Ortho/Polar의 기준이다.
    pub reference: Option<Vec2>,
    pub px_per_mm: f64,
    pub enter_px: f64,
    pub exit_px: f64,
    pub previous: Option<SnapHit>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SnapResult {
    pub hit: Option<SnapHit>,
    /// 진입 반경 안의 서로 다른 객체 후보 수. 2개 이상이면 루페를 연다.
    pub candidates: usize,
}

impl SnapResult {
    pub fn point_or(&self, cursor: Vec2) -> Vec2 {
        self.hit.map_or(cursor, |h| h.point)
    }
}

impl Document {
    pub fn snap(&self, settings: &SnapSettings, q: &SnapQuery) -> SnapResult {
        let constraint = q.reference.and_then(|r| constrain(settings, r, q.cursor));
        let allowed = |p: Vec2| match constraint {
            // 구속선 위에 있는 후보만 받아들인다.
            Some((r, dir, _)) => crate::geom::cross(dir, p - r).abs() <= 1e-6,
            None => true,
        };
        let exit = q.exit_px.max(q.enter_px) / q.px_per_mm;
        let enter = q.enter_px / q.px_per_mm;
        let mut found = self.candidates(settings, q.cursor, exit, q.reference);
        found.retain(|h| allowed(h.point));
        found.sort_by(|a, b| {
            let (da, db) = (a.point.distance(q.cursor), b.point.distance(q.cursor));
            // 화면에서 구분되지 않는 거리 차(0.001px)는 동률로 본다.
            let quant = |d: f64| (d * q.px_per_mm * 1000.0).round();
            quant(da).total_cmp(&quant(db)).then(a.kind.cmp(&b.kind)).then(a.entity.cmp(&b.entity))
        });
        let near: Vec<_> = found.iter().filter(|h| h.point.distance(q.cursor) <= enter).collect();
        let mut distinct: Vec<Vec2> = vec![];
        for h in &near {
            if distinct.iter().all(|p| p.distance(h.point) > EPS) {
                distinct.push(h.point);
            }
        }
        let candidates = distinct.len();
        let kept = q.previous.filter(|p| found.contains(p)).filter(|p| {
            // 이탈 반경 안에서는 유지하되 더 가까운 후보가 진입하면 바꾼다.
            near.first().is_none_or(|n| n.point.distance(p.point) <= EPS)
        });
        if let Some(hit) = kept.or_else(|| near.first().map(|h| **h)) {
            return SnapResult { hit: Some(hit), candidates };
        }
        if settings.is_enabled(SnapKind::Grid) {
            let base = constraint.map_or(q.cursor, |(_, _, h)| h.point);
            let step = self.grid_step_mm();
            // -0.0을 남기지 않는다.
            let p = (base / step).round() * step + Vec2::ZERO;
            let radius =
                if q.previous.is_some_and(|h| h.kind == SnapKind::Grid && h.point == p) { exit } else { enter };
            if p.distance(q.cursor) <= radius && allowed(p) {
                return SnapResult { hit: Some(SnapHit { kind: SnapKind::Grid, point: p, entity: None }), candidates };
            }
        }
        SnapResult { hit: constraint.map(|(_, _, h)| h), candidates }
    }

    fn candidates(&self, s: &SnapSettings, cursor: Vec2, radius: f64, reference: Option<Vec2>) -> Vec<SnapHit> {
        let area = Aabb::around(cursor, radius);
        let near: Vec<_> = self.query(area).into_iter().filter(|e| self.is_editable(e)).collect();
        let mut out = vec![];
        let mut pieces: Vec<(EntityId, Seg, Aabb)> = vec![];
        for e in near {
            let mut add = |kind, point: Vec2| {
                if s.is_enabled(kind) && point.distance(cursor) <= radius {
                    out.push(SnapHit { kind, point, entity: Some(e.id) });
                }
            };
            if let Geometry::Text { position, .. } = &e.geometry {
                add(SnapKind::Endpoint, *position);
                continue;
            }
            if e.geometry.is_annotation() {
                continue;
            }
            for seg in e.geometry.segments() {
                let full = matches!(seg, Seg::Arc { sweep, .. } if sweep.abs() >= std::f64::consts::TAU - 1e-9);
                if !full {
                    add(SnapKind::Endpoint, seg.start());
                    add(SnapKind::Endpoint, seg.end());
                    add(SnapKind::Midpoint, seg.point_at(0.5));
                }
                if let Seg::Arc { center, radius: r, start, sweep } = seg {
                    add(SnapKind::Center, center);
                    for i in 0..4 {
                        let a = i as f64 * FRAC_PI_2;
                        if Seg::arc_param(r, start, sweep, a).is_some() {
                            add(SnapKind::Quadrant, center + unit(a) * r);
                        }
                    }
                }
                if let Some(from) = reference {
                    for foot in feet(&seg, from) {
                        if foot.distance(from) > EPS {
                            add(SnapKind::Perpendicular, foot);
                        }
                    }
                }
                let bounds = seg.bbox();
                if bounds.intersects(area) {
                    pieces.push((e.id, seg, bounds));
                }
            }
        }
        if s.is_enabled(SnapKind::Intersection) {
            keep_nearest(&mut pieces, cursor);
            for (i, (id, a, a_bounds)) in pieces.iter().enumerate() {
                // 교차 판정이 끝점을 EPS만큼 허용하므로 경계 검사도 같은 여유를 둔다.
                let reach = a_bounds.inflate(EPS);
                for (other, b, b_bounds) in &pieces[i + 1..] {
                    if id == other || !reach.intersects(*b_bounds) {
                        continue;
                    }
                    out.extend(
                        a.intersect(b).into_iter().filter(|p| p.distance(cursor) <= radius).map(|point| SnapHit {
                            kind: SnapKind::Intersection,
                            point,
                            entity: Some(*id),
                        }),
                    );
                }
            }
        }
        out
    }
}

/// 커서에서 유한한 조각까지의 거리가 가까운 순으로 상한만큼만 남긴다. 동률은 ID와 원래 조각 순서로 정한다.
///
/// 남긴 조각은 다시 원래 순서로 돌려놓는다. 커서가 움직여 거리 순위가 바뀌어도 같은 쌍은 같은 방향으로
/// 계산되어 교차점 좌표가 흔들리지 않으므로 이탈 반경의 스냅 유지가 끊기지 않는다.
fn keep_nearest(pieces: &mut Vec<(EntityId, Seg, Aabb)>, cursor: Vec2) {
    if pieces.len() <= MAX_INTERSECTION_PIECES {
        return;
    }
    // `pieces`는 ID 오름차순이고 같은 객체 안에서는 조각 순서이므로 위치가 곧 동률 기준이다.
    let mut order: Vec<(f64, usize)> = pieces.iter().enumerate().map(|(i, p)| (p.1.distance(cursor), i)).collect();
    order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    order.truncate(MAX_INTERSECTION_PIECES);
    order.sort_unstable_by_key(|&(_, i)| i);
    *pieces = order.into_iter().map(|(_, i)| pieces[i]).collect();
}

/// 기준점에서 조각에 내린 수선의 발(유효 구간 안).
fn feet(seg: &Seg, from: Vec2) -> Vec<Vec2> {
    let points = match *seg {
        Seg::Line { a, b } => {
            let d = b - a;
            vec![a + d * ((from - a).dot(d) / d.length_squared())]
        }
        Seg::Arc { center, radius, .. } => match (from - center).try_normalize() {
            Some(d) => vec![center + d * radius, center - d * radius],
            None => vec![],
        },
    };
    points.into_iter().filter(|p| seg.distance(*p) <= EPS).collect()
}

/// 커서를 허용 각도의 직선에 투영한다: (기준점, 방향, 결과).
fn constrain(s: &SnapSettings, r: Vec2, cursor: Vec2) -> Option<(Vec2, Vec2, SnapHit)> {
    let v = cursor - r;
    if v.length() <= EPS {
        return None;
    }
    let (kind, dir) = if s.is_enabled(SnapKind::Ortho) {
        (SnapKind::Ortho, if v.x.abs() >= v.y.abs() { Vec2::X } else { Vec2::Y })
    } else if s.is_enabled(SnapKind::Polar) {
        (SnapKind::Polar, unit((v.to_angle() / s.polar_step).round() * s.polar_step))
    } else {
        return None;
    };
    Some((r, dir, SnapHit { kind, point: r + dir * v.dot(dir), entity: None }))
}

/// 손가락이 가리지 않도록 터치점을 띄운 화면 위치를 계산한다.
#[derive(Debug, Clone, Copy, Default)]
pub struct PointerOffset {
    below: bool,
}

impl PointerOffset {
    const OFFSET_DP: f64 = 48.0;
    const FLIP_DP: f64 = 56.0;
    const HYSTERESIS_DP: f64 = 8.0;

    /// 스타일러스처럼 정밀한 입력은 이 함수를 거치지 않는다.
    pub fn apply(&mut self, touch_px: Vec2, density: f64) -> Vec2 {
        let top_dp = touch_px.y / density;
        let limit = Self::FLIP_DP + if self.below { Self::HYSTERESIS_DP } else { 0.0 };
        self.below = top_dp < limit;
        let dy = Self::OFFSET_DP * density;
        touch_px + Vec2::new(0.0, if self.below { dy } else { -dy })
    }
}
