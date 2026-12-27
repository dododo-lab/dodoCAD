use crate::geom::Aabb;
use crate::{Document, EntityId, Geometry, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxMode {
    /// 좌→우. 완전히 포함된 형상만.
    Window,
    /// 우→좌. 포함되거나 교차하는 형상.
    Crossing,
}

impl BoxMode {
    pub fn from_drag(start_x: f64, end_x: f64) -> Self {
        if end_x >= start_x { Self::Window } else { Self::Crossing }
    }
}

impl Document {
    /// `radius`(mm) 안에서 가장 가까운 편집 가능 형상. 동률은 작은 ID가 우선이다.
    pub fn hit_test(&self, p: Vec2, radius: f64) -> Option<EntityId> {
        self.query(Aabb::around(p, radius))
            .into_iter()
            .filter(|e| self.is_editable(e))
            .map(|e| (e.geometry.distance(p), e.id))
            .filter(|&(d, _)| d <= radius)
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, id)| id)
    }

    pub fn box_select(&self, a: Vec2, b: Vec2, mode: BoxMode) -> Vec<EntityId> {
        let area = Aabb::from_points([a, b]);
        self.query(area)
            .into_iter()
            .filter(|e| self.is_editable(e))
            .filter(|e| match mode {
                BoxMode::Window => area.contains_box(e.geometry.bbox()),
                BoxMode::Crossing => crosses(&e.geometry, area),
            })
            .map(|e| e.id)
            .collect()
    }
}

fn crosses(g: &Geometry, area: Aabb) -> bool {
    let edges = area.edges();
    g.segments()
        .iter()
        .any(|s| area.contains(s.start()) || area.contains(s.end()) || edges.iter().any(|e| !s.intersect(e).is_empty()))
}
