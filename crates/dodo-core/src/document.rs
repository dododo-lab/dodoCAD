use crate::geom::{Aabb, Seg};
use crate::{CadError, Camera2D, Entity, EntityId, Geometry, LayerId, Result, Vec2};
use rstar::{AABB, RTree, RTreeObject};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LineType {
    #[default]
    Continuous,
    /// 12/4/2/4 px 중심선.
    Center,
    /// 6/4 px 숨은선.
    Hidden,
}

impl LineType {
    const ALL: [(Self, &'static str); 3] =
        [(Self::Continuous, "continuous"), (Self::Center, "center"), (Self::Hidden, "hidden")];

    /// 문서와 화면이 함께 쓰는 이름.
    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(t, _)| *t == self).map_or("continuous", |(_, n)| n)
    }
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, n)| *n == name).map(|(t, _)| *t)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layer {
    pub id: LayerId,
    pub name: String,
    /// sRGB 8비트.
    pub color: [u8; 3],
    pub visible: bool,
    pub locked: bool,
    #[serde(default)]
    pub line_type: LineType,
    /// 이 레이어의 닫힌 윤곽을 돌출 단면으로 쓰는지.
    pub extrudable: bool,
}

impl Layer {
    pub fn color_hex(&self) -> String {
        let [r, g, b] = self.color;
        format!("#{r:02X}{g:02X}{b:02X}")
    }
}

/// `#RRGGBB`를 읽는다.
pub fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let hex = s.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let v = u32::from_str_radix(hex, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

pub const DEFAULT_GRID_STEP_MM: f64 = 10.0;

/// 기본 레이어 ID. 디자인 시스템의 8종 순서와 같다.
pub mod layers {
    pub const OUTLINE: u64 = 1;
    pub const HOLES: u64 = 2;
    pub const CENTER: u64 = 3;
    pub const DIMENSION: u64 = 4;
    pub const HIDDEN: u64 = 5;
    pub const AUXILIARY: u64 = 6;
    pub const HATCH: u64 = 7;
    pub const NOTE: u64 = 8;
}

pub fn default_layers() -> Vec<Layer> {
    use LineType::*;
    [
        ("외곽", 0xDCEAFA, Continuous, true),
        ("볼트 홀", 0x71CEFF, Continuous, true),
        ("중심선", 0xF1B971, Center, false),
        ("치수", 0x50E4CF, Continuous, false),
        ("숨은선", 0xACBBD0, Hidden, false),
        ("보조선", 0xC19AFF, Continuous, false),
        ("해치", 0xEB96CF, Continuous, false),
        ("주석", 0xFFF28C, Continuous, false),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (name, rgb, line_type, extrudable))| Layer {
        id: i as u64 + 1,
        name: name.into(),
        color: [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8],
        visible: true,
        locked: false,
        line_type,
        extrudable,
    })
    .collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct IndexItem {
    id: EntityId,
    bounds: Aabb,
}

impl RTreeObject for IndexItem {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        AABB::from_corners(self.bounds.min.to_array(), self.bounds.max.to_array())
    }
}

/// R*-Tree 공간 인덱스. 호의 중심도 스냅 후보가 되도록 경계에 포함하므로 실제 bbox의 상위 집합이다.
#[derive(Debug, Clone, Default)]
struct SpatialIndex {
    tree: RTree<IndexItem>,
    items: HashMap<EntityId, IndexItem>,
}

impl SpatialIndex {
    fn item(e: &Entity) -> IndexItem {
        let bounds = e.geometry.segments().iter().fold(Aabb::EMPTY, |b, s| {
            let b = b.union(s.bbox());
            match s {
                Seg::Arc { center, .. } => b.include(*center),
                Seg::Line { .. } => b,
            }
        });
        IndexItem { id: e.id, bounds }
    }
    fn remove(&mut self, id: EntityId) {
        if let Some(item) = self.items.remove(&id) {
            self.tree.remove(&item);
        }
    }
    fn insert(&mut self, e: &Entity) {
        self.remove(e.id);
        let item = Self::item(e);
        self.items.insert(e.id, item);
        self.tree.insert(item);
    }
    fn rebuild<'a>(entities: impl Iterator<Item = &'a Entity>) -> Self {
        let items: HashMap<_, _> = entities.map(|e| (e.id, Self::item(e))).collect();
        Self { tree: RTree::bulk_load(items.values().copied().collect()), items }
    }
}

/// 도면. 변경은 [`crate::Editor`]의 명령을 거쳐야 이력에 남는다.
#[derive(Debug, Clone)]
pub struct Document {
    pub name: String,
    pub camera: Camera2D,
    layers: Vec<Layer>,
    /// `layers`에서 파생한 ID → 위치. 저장하지 않으며 [`Self::reindex_layers`]만 고친다.
    layer_index: HashMap<LayerId, usize>,
    pub(crate) active_layer: Option<LayerId>,
    pub(crate) height_mm: f64,
    /// 스냅과 2D·3D 격자가 함께 쓰는 간격. 시점처럼 이력에는 남기지 않는다.
    grid_step_mm: f64,
    pub(crate) next_id: EntityId,
    entities: BTreeMap<EntityId, Entity>,
    index: SpatialIndex,
}

impl Default for Document {
    fn default() -> Self {
        Self::new("새 도면")
    }
}

impl Document {
    pub fn new(name: impl Into<String>) -> Self {
        let mut doc = Self {
            name: name.into(),
            camera: Camera2D::default(),
            layers: default_layers(),
            layer_index: HashMap::new(),
            active_layer: Some(layers::OUTLINE),
            height_mm: 18.0,
            grid_step_mm: DEFAULT_GRID_STEP_MM,
            next_id: 1,
            entities: BTreeMap::new(),
            index: SpatialIndex::default(),
        };
        doc.reindex_layers();
        doc
    }

    /// 파일에서 읽은 구성 요소를 검증해 문서를 만든다. 인덱스는 새로 구축한다.
    pub(crate) fn from_parts(
        name: String,
        camera: Camera2D,
        layers: Vec<Layer>,
        active_layer: Option<LayerId>,
        height_mm: f64,
        next_id: EntityId,
        entities: Vec<Entity>,
    ) -> Result<Self> {
        let bad = |m: String| Err(CadError::Json(m));
        let mut seen = std::collections::HashSet::new();
        for l in &layers {
            // JNI의 Long으로 왕복할 수 있는 양수만 허용한다.
            if l.id == 0 || l.id > i64::MAX as u64 || !seen.insert(l.id) {
                return bad(format!("레이어 ID가 잘못되었습니다: {}", l.id));
            }
        }
        if active_layer.is_some_and(|id| !seen.contains(&id)) {
            return bad("활성 레이어가 존재하지 않습니다".into());
        }
        if !(height_mm.is_finite() && height_mm > 0.0) {
            return bad("돌출 높이는 양수여야 합니다".into());
        }
        if !camera.is_valid() {
            return bad("카메라 값이 유효하지 않습니다".into());
        }
        let mut map = BTreeMap::new();
        for e in entities {
            if e.id == 0 || e.id >= i64::MAX as u64 {
                return bad(format!("엔티티 ID가 잘못되었습니다: {}", e.id));
            }
            if !seen.contains(&e.layer) {
                return bad(format!("엔티티 {}의 레이어가 없습니다", e.id));
            }
            e.geometry.validate().map_err(|err| CadError::Json(format!("엔티티 {}: {err}", e.id)))?;
            let id = e.id;
            if map.insert(id, e).is_some() {
                return bad(format!("엔티티 ID가 중복되었습니다: {id}"));
            }
        }
        let min_next = map.last_key_value().map_or(1, |(id, _)| id + 1);
        let mut doc = Self {
            name,
            camera,
            layers,
            layer_index: HashMap::new(),
            active_layer,
            height_mm,
            grid_step_mm: DEFAULT_GRID_STEP_MM,
            next_id: next_id.clamp(min_next, i64::MAX as u64),
            index: SpatialIndex::rebuild(map.values()),
            entities: map,
        };
        doc.reindex_layers();
        Ok(doc)
    }

    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }
    pub fn layer(&self, id: LayerId) -> Option<&Layer> {
        self.layers.get(*self.layer_index.get(&id)?)
    }

    /// 레이어 목록의 추가·삭제·교체는 모두 여기를 거쳐 파생 인덱스를 함께 맞춘다.
    pub(crate) fn edit_layers(&mut self, edit: impl FnOnce(&mut Vec<Layer>)) {
        edit(&mut self.layers);
        self.reindex_layers();
    }
    fn reindex_layers(&mut self) {
        self.layer_index.clear();
        self.layer_index.extend(self.layers.iter().enumerate().map(|(i, l)| (l.id, i)));
    }
    pub fn active_layer(&self) -> Option<LayerId> {
        self.active_layer
    }
    pub fn height_mm(&self) -> f64 {
        self.height_mm
    }
    pub fn grid_step_mm(&self) -> f64 {
        self.grid_step_mm
    }
    /// 그리드 간격을 바꾸고 실제로 달라졌는지 돌려준다.
    pub fn set_grid_step(&mut self, mm: f64) -> Result<bool> {
        if !(mm.is_finite() && (1e-3..=1e6).contains(&mm)) {
            return Err(CadError::geometry("그리드 간격은 0.001 이상 1,000,000 이하의 수여야 합니다"));
        }
        let changed = self.grid_step_mm != mm;
        self.grid_step_mm = mm;
        Ok(changed)
    }
    pub fn entities(&self) -> impl ExactSizeIterator<Item = &Entity> {
        self.entities.values()
    }
    pub fn entity(&self, id: EntityId) -> Option<&Entity> {
        self.entities.get(&id)
    }
    pub fn is_visible(&self, e: &Entity) -> bool {
        self.layer(e.layer).is_some_and(|l| l.visible)
    }
    /// 선택·편집·스냅 대상이 될 수 있는지(보이고 잠기지 않음).
    pub fn is_editable(&self, e: &Entity) -> bool {
        self.layer(e.layer).is_some_and(|l| l.visible && !l.locked)
    }

    pub(crate) fn put(&mut self, e: Entity) {
        self.index.insert(&e);
        self.entities.insert(e.id, e);
    }
    pub(crate) fn take(&mut self, id: EntityId) -> Option<Entity> {
        self.index.remove(id);
        self.entities.remove(&id)
    }

    /// 상자와 경계가 겹치는 엔티티 후보. ID 오름차순이며 표시 여부는 거르지 않는다.
    pub fn query(&self, area: Aabb) -> Vec<&Entity> {
        if area.is_empty() {
            return vec![];
        }
        let envelope = AABB::from_corners(area.min.to_array(), area.max.to_array());
        let mut ids: Vec<_> = self.index.tree.locate_in_envelope_intersecting(envelope).map(|i| i.id).collect();
        ids.sort_unstable();
        ids.iter().filter_map(|id| self.entities.get(id)).collect()
    }

    /// 보이는 형상 전체의 경계. 비어 있으면 `None`.
    pub fn bounds(&self) -> Option<Aabb> {
        let b = self.entities().filter(|e| self.is_visible(e)).fold(Aabb::EMPTY, |b, e| b.union(e.geometry.bbox()));
        (!b.is_empty()).then_some(b)
    }

    /// 화면 맞춤 카메라. 빈 도면이면 원점 주변 200mm를 보여 준다.
    pub fn fit_camera(&self, viewport: Vec2, padding_px: f64) -> Camera2D {
        let b = self.bounds().unwrap_or(Aabb::around(Vec2::ZERO, 100.0));
        Camera2D::fit(b, viewport, padding_px)
    }

    pub(crate) fn add_unlogged(&mut self, layer: LayerId, geometry: Geometry, construction: bool) -> EntityId {
        let id = self.next_id;
        self.next_id += 1;
        self.put(Entity { id, layer, construction, geometry });
        id
    }

    /// 인덱스가 문서와 정확히 일치하는지 검사한다(테스트·진단용).
    pub fn index_is_consistent(&self) -> bool {
        self.index.tree.size() == self.entities.len()
            && self.index.items.len() == self.entities.len()
            && self.entities.values().all(|e| self.index.items.get(&e.id) == Some(&SpatialIndex::item(e)))
            && self.index.tree.iter().all(|i| self.index.items.get(&i.id) == Some(i))
            && self.layer_index.len() == self.layers.len()
            && self.layers.iter().enumerate().all(|(i, l)| self.layer_index.get(&l.id) == Some(&i))
    }

    /// 카메라·그리드 간격 같은 보기 설정과 인덱스를 제외한 도면 내용 비교.
    pub fn same_content(&self, other: &Self) -> bool {
        self.layers == other.layers
            && self.active_layer == other.active_layer
            && self.height_mm == other.height_mm
            && self.entities == other.entities
    }
}
