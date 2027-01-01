//! 편집 명령. 모든 명령은 결과를 먼저 계산·검증한 뒤 한 번에 커밋하므로 실패 시 문서가 그대로다.

use crate::document::{Layer, LineType, layers, parse_hex};
use crate::geom::{Aabb, EPS, Seg, Similarity, cross, norm_angle, path_area};
use crate::history::{Change, History};
use crate::{CadError, Document, Entity, EntityId, Geometry, LayerId, PolyVertex, Result, Vec2};
use std::f64::consts::TAU;

mod topology;

pub use topology::{JOIN_TOLERANCE_MM, Rebuild, plan_explode, plan_join};

/// 배열 한 번에 더할 수 있는 객체 수.
pub const MAX_ARRAY_COPIES: usize = 500;
pub const ARRAY_LIMIT_MESSAGE: &str = "사본은 최대 500개까지 만들 수 있습니다. 개수를 줄이세요.";

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// `layer`가 없으면 활성 레이어에 그린다.
    Draw {
        layer: Option<LayerId>,
        geometry: Vec<Geometry>,
    },
    Replace {
        id: EntityId,
        geometry: Geometry,
    },
    Move {
        ids: Vec<EntityId>,
        delta: Vec2,
    },
    Copy {
        ids: Vec<EntityId>,
        delta: Vec2,
    },
    /// 각도는 라디안, 반시계 양수.
    Rotate {
        ids: Vec<EntityId>,
        center: Vec2,
        angle: f64,
    },
    Scale {
        ids: Vec<EntityId>,
        center: Vec2,
        factor: f64,
    },
    Mirror {
        ids: Vec<EntityId>,
        a: Vec2,
        b: Vec2,
        keep_original: bool,
    },
    /// `side`가 있는 쪽으로 거리만큼 평행한 사본을 만든다.
    Offset {
        id: EntityId,
        distance: f64,
        side: Vec2,
    },
    /// 다른 형상과의 교차점 사이에서 `pick`이 속한 구간을 제거한다.
    Trim {
        id: EntityId,
        pick: Vec2,
    },
    /// 두 직선(또는 같은 폴리선의 이웃한 두 변)을 호로 잇는다. `pick` 쪽이 남는다.
    Fillet {
        first: EntityId,
        pick_first: Vec2,
        second: EntityId,
        pick_second: Vec2,
        radius: f64,
    },
    /// 열린 선·호·폴리선에서 `pick`과 가까운 끝을 처음 만나는 보이는 경계까지 늘인다.
    Extend {
        id: EntityId,
        pick: Vec2,
    },
    /// 두 직선(또는 한 외곽선의 이웃한 두 직선 변)을 교점에서 `distance`씩 물려 직선으로 잇는다.
    /// `pick` 쪽이 남고 0이면 교점만 공유한다.
    Chamfer {
        first: EntityId,
        pick_first: Vec2,
        second: EntityId,
        pick_second: Vec2,
        distance: f64,
    },
    /// 형상을 다른 레이어로 옮긴다. 활성 레이어는 그대로다.
    SetEntityLayer {
        ids: Vec<EntityId>,
        layer: LayerId,
    },
    SetEntityConstruction {
        ids: Vec<EntityId>,
        construction: bool,
    },
    /// 원본을 첫 칸으로 보고 가로 `dx`, 세로 `dy` 간격의 나머지 칸에 사본을 놓는다.
    RectangularArray {
        ids: Vec<EntityId>,
        rows: usize,
        cols: usize,
        dx: f64,
        dy: f64,
    },
    /// 원본을 포함해 `count`세트를 `angle`(라디안, 반시계 양수)에 고르게 놓는다. 한 바퀴가 아니면 끝 각도를 포함한다.
    PolarArray {
        ids: Vec<EntityId>,
        center: Vec2,
        count: usize,
        angle: f64,
        /// 거짓이면 방향과 세트 안 배치를 유지한 채 옮기기만 한다.
        rotate_items: bool,
    },
    Delete {
        ids: Vec<EntityId>,
    },
    /// 사각형과 폴리선을 구간마다 독립된 선·호로 나눈다. 나눌 수 없는 형상은 그대로 둔다.
    Explode {
        ids: Vec<EntityId>,
    },
    /// 끝점이 맞닿은 열린 선·호·폴리선을 가장 적은 수의 폴리선으로 잇는다.
    Join {
        ids: Vec<EntityId>,
    },
    SetLayerVisible {
        layer: LayerId,
        visible: bool,
    },
    SetLayerLocked {
        layer: LayerId,
        locked: bool,
    },
    SetActiveLayer {
        layer: LayerId,
    },
    /// 표시·잠금 해제 상태의 레이어를 목록 끝에 더하고 활성화한다.
    AddLayer {
        name: String,
        color: [u8; 3],
    },
    /// 레이어의 이름·색·선종·돌출 포함만 바꾼다. 표시·잠금·순서는 그대로다.
    UpdateLayer {
        layer: LayerId,
        name: String,
        color: [u8; 3],
        line_type: LineType,
        extrudable: bool,
    },
    /// 레이어를 지우고 소속 형상을 남은 레이어로 옮긴다. 마지막 레이어는 지울 수 없다.
    DeleteLayer {
        layer: LayerId,
    },
    SetHeight {
        mm: f64,
    },
}

/// 문서·이력·선택을 묶은 편집 세션.
#[derive(Debug, Clone, Default)]
pub struct Editor {
    doc: Document,
    history: History,
    selection: Vec<EntityId>,
}

impl Editor {
    pub fn new(doc: Document) -> Self {
        Self { doc, history: History::default(), selection: vec![] }
    }
    pub fn doc(&self) -> &Document {
        &self.doc
    }
    /// 이력 대상이 아닌 시점만 바꾼다.
    pub fn camera_mut(&mut self) -> &mut crate::Camera2D {
        &mut self.doc.camera
    }
    /// 그리드 간격은 보기 설정이라 이력에 남기지 않는다. 달라졌으면 참.
    pub fn set_grid_step(&mut self, mm: f64) -> Result<bool> {
        self.doc.set_grid_step(mm)
    }
    /// 새 레이어의 ID를 돌려준다. 색은 `#RRGGBB`.
    pub fn add_layer(&mut self, name: &str, color_hex: &str) -> Result<LayerId> {
        let color = parse_hex(color_hex).ok_or_else(|| CadError::geometry("색상은 #RRGGBB 형식이어야 합니다"))?;
        self.execute(Command::AddLayer { name: name.into(), color })?;
        Ok(self.doc.layers().last().expect("바로 위에서 더했다").id)
    }
    pub fn delete_layer(&mut self, layer: LayerId) -> Result<()> {
        self.execute(Command::DeleteLayer { layer }).map(|_| ())
    }
    pub fn history(&self) -> &History {
        &self.history
    }
    pub fn selection(&self) -> &[EntityId] {
        &self.selection
    }
    /// 존재하고 편집 가능한 엔티티만 남겨 선택한다.
    pub fn select(&mut self, ids: impl IntoIterator<Item = EntityId>) {
        self.selection = ids.into_iter().collect();
        self.prune_selection();
    }
    pub fn toggle_selected(&mut self, id: EntityId) {
        if let Some(i) = self.selection.iter().position(|&s| s == id) {
            self.selection.remove(i);
        } else {
            self.selection.push(id);
            self.prune_selection();
        }
    }
    fn prune_selection(&mut self) {
        let doc = &self.doc;
        self.selection.retain(|&id| doc.entity(id).is_some_and(|e| doc.is_editable(e)));
        self.selection.sort_unstable();
        self.selection.dedup();
    }
    pub fn undo(&mut self) -> bool {
        let done = self.history.undo(&mut self.doc, &mut self.selection);
        self.prune_selection();
        done
    }
    pub fn redo(&mut self) -> bool {
        let done = self.history.redo(&mut self.doc, &mut self.selection);
        self.prune_selection();
        done
    }

    /// 슬라이더처럼 연속된 높이 변경을 직전 높이 이력에 합친다.
    pub fn drag_height(&mut self, mm: f64) -> Result<()> {
        check_height(mm)?;
        if !self.history.merge_height(&mut self.doc, mm) {
            self.execute(Command::SetHeight { mm })?;
        }
        Ok(())
    }

    /// 명령을 원자적으로 실행하고 새로 만들었거나 바꾼 엔티티 ID를 반환한다.
    ///
    /// 분해와 결합은 원본이 사라지므로 결과를 새로 선택하고, 되돌리거나 다시 실행할 때 선택도 함께 복원한다.
    pub fn execute(&mut self, command: Command) -> Result<Vec<EntityId>> {
        let reselects = matches!(command, Command::Explode { .. } | Command::Join { .. });
        let mut plan = Plan { doc: &self.doc, next_id: self.doc.next_id, changes: vec![] };
        plan.build(command)?;
        let Plan { next_id, changes, .. } = plan;
        for c in &changes {
            if let Change::Entity { after: Some(e), .. } = c {
                e.geometry.validate()?;
            }
        }
        let touched: Vec<EntityId> = changes
            .iter()
            .filter_map(|c| match c {
                Change::Entity { after: Some(e), .. } => Some(e.id),
                _ => None,
            })
            .collect();
        self.doc.next_id = next_id;
        let selection = reselects.then(|| (std::mem::replace(&mut self.selection, touched.clone()), touched.clone()));
        self.history.commit(&mut self.doc, changes, selection);
        self.prune_selection();
        Ok(touched)
    }
}

fn check_height(mm: f64) -> Result<()> {
    if mm.is_finite() && mm > 0.0 && mm <= 1e6 {
        Ok(())
    } else {
        Err(CadError::geometry("높이는 양수여야 합니다"))
    }
}

/// 중복을 없앤 편집 대상. 비어 있으면 오류다.
fn targets(mut ids: Vec<EntityId>) -> Result<Vec<EntityId>> {
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() { Err(CadError::NotFound("선택한 형상이 없습니다".into())) } else { Ok(ids) }
}

/// 원본을 포함한 세트 수로 만들 사본이 상한 안인지 할당하기 전에 확인한다. 세트 수가 넘쳤으면 `None`이다.
fn check_copies(ids: usize, sets: Option<usize>) -> Result<()> {
    let copies = sets.and_then(|n| n.checked_sub(1)).and_then(|n| ids.checked_mul(n));
    if copies.is_some_and(|n| n <= MAX_ARRAY_COPIES) { Ok(()) } else { Err(CadError::geometry(ARRAY_LIMIT_MESSAGE)) }
}

/// 형상들의 월드 축 기준 합집합 경계. 없는 ID는 건너뛴다.
pub fn bounds_of(doc: &Document, ids: &[EntityId]) -> Aabb {
    ids.iter().filter_map(|id| doc.entity(*id)).fold(Aabb::EMPTY, |b, e| b.union(e.geometry.bbox()))
}

/// 보이고 잠기지 않은 레이어의 형상.
fn editable(doc: &Document, id: EntityId) -> Result<&Entity> {
    let e = doc.entity(id).ok_or_else(|| CadError::NotFound(format!("형상 {id}을(를) 찾을 수 없습니다")))?;
    open_layer(doc, e.layer)?;
    Ok(e)
}

fn open_layer(doc: &Document, id: LayerId) -> Result<()> {
    let l = layer(doc, id)?;
    if l.locked {
        return Err(CadError::LayerLocked(l.name.clone()));
    }
    if !l.visible {
        return Err(CadError::NotFound(format!("숨긴 레이어입니다: {}", l.name)));
    }
    Ok(())
}

fn layer(doc: &Document, id: LayerId) -> Result<&Layer> {
    doc.layer(id).ok_or_else(|| CadError::NotFound(format!("레이어 {id}을(를) 찾을 수 없습니다")))
}

/// 앞뒤 공백을 없앤 레이어 이름. `own`은 이름을 바꾸는 레이어 자신이라 중복으로 보지 않는다.
fn layer_name(doc: &Document, name: &str, own: Option<LayerId>) -> Result<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().any(char::is_control) || name.chars().count() > 255 {
        return Err(CadError::geometry("레이어 이름은 줄바꿈 없는 1~255자여야 합니다"));
    }
    // DXF는 레이어 이름의 대소문자를 구분하지 않는다.
    let key = name.to_lowercase();
    if doc.layers().iter().any(|l| Some(l.id) != own && l.name.trim().to_lowercase() == key) {
        return Err(CadError::geometry(format!("같은 이름의 레이어가 있습니다: {name}")));
    }
    Ok(name.into())
}

struct Plan<'a> {
    doc: &'a Document,
    next_id: EntityId,
    changes: Vec<Change>,
}

impl Plan<'_> {
    fn editable(&self, id: EntityId) -> Result<&Entity> {
        editable(self.doc, id)
    }
    /// 원본을 모두 지우고 계획한 형상을 새로 만든다.
    fn rebuild(&mut self, plan: Vec<Rebuild>) -> Result<()> {
        for id in plan.iter().flat_map(|r| &r.sources) {
            let before = Some(self.editable(*id)?.clone());
            self.changes.push(Change::Entity { before, after: None });
        }
        for r in plan {
            let base = self.editable(r.sources[0])?;
            let (layer, construction) = (base.layer, base.construction);
            for g in r.geometry {
                self.create(layer, construction, g);
            }
        }
        Ok(())
    }
    fn create(&mut self, layer: LayerId, construction: bool, geometry: Geometry) {
        let after = Entity { id: self.next_id, layer, construction, geometry };
        self.next_id += 1;
        self.changes.push(Change::Entity { before: None, after: Some(after) });
    }
    fn replace(&mut self, before: Entity, geometry: Geometry) {
        let after = Entity { geometry, ..before.clone() };
        self.changes.push(Change::Entity { before: Some(before), after: Some(after) });
    }
    /// 달라진 것이 없으면 이력을 남기지 않는다.
    fn update(&mut self, before: Entity, after: Entity) {
        if before != after {
            self.changes.push(Change::Entity { before: Some(before), after: Some(after) });
        }
    }
    fn each(&mut self, ids: Vec<EntityId>, edit: impl Fn(&mut Entity)) -> Result<()> {
        for id in targets(ids)? {
            let before = self.editable(id)?.clone();
            let mut after = before.clone();
            edit(&mut after);
            self.update(before, after);
        }
        Ok(())
    }
    /// 원본은 그대로 두고 변환마다 한 세트씩 복사한다.
    fn array(&mut self, ids: &[EntityId], sets: impl Iterator<Item = Similarity>) -> Result<()> {
        let sources = ids.iter().map(|&id| self.editable(id).cloned()).collect::<Result<Vec<_>>>()?;
        for m in sets {
            for e in &sources {
                self.create(e.layer, e.construction, e.geometry.transform(&m));
            }
        }
        Ok(())
    }
    fn rectangular_array(&mut self, ids: Vec<EntityId>, rows: usize, cols: usize, dx: f64, dy: f64) -> Result<()> {
        let ids = targets(ids)?;
        if rows == 0 || cols == 0 {
            return Err(CadError::geometry("행 수와 열 수는 1 이상이어야 합니다"));
        }
        if rows == 1 && cols == 1 {
            return Err(CadError::geometry("행 또는 열을 2 이상으로 늘리세요"));
        }
        if !(dx.is_finite() && dy.is_finite()) || (cols > 1 && dx.abs() <= EPS) || (rows > 1 && dy.abs() <= EPS) {
            return Err(CadError::geometry("복사하는 방향의 간격은 0이 아닌 수여야 합니다"));
        }
        check_copies(ids.len(), rows.checked_mul(cols))?;
        let cells = (0..rows).flat_map(|r| (0..cols).map(move |c| (r, c))).skip(1);
        self.array(&ids, cells.map(|(r, c)| Similarity::translation(Vec2::new(c as f64 * dx, r as f64 * dy))))
    }
    fn polar_array(
        &mut self,
        ids: Vec<EntityId>,
        center: Vec2,
        count: usize,
        angle: f64,
        rotate_items: bool,
    ) -> Result<()> {
        let ids = targets(ids)?;
        if count < 2 {
            return Err(CadError::geometry("총 개수는 2 이상이어야 합니다"));
        }
        if !(angle != 0.0 && angle.abs() <= TAU + 1e-9) {
            return Err(CadError::geometry("전체 각도는 0°를 제외한 −360°~360°여야 합니다"));
        }
        if !center.is_finite() {
            return Err(CadError::geometry("배열 중심을 확인하세요"));
        }
        check_copies(ids.len(), Some(count))?;
        // 한 바퀴면 마지막 세트가 원본과 겹치지 않게 한 칸을 비운다.
        let steps = if angle.abs() >= TAU - 1e-9 { count } else { count - 1 };
        let pivot = bounds_of(self.doc, &ids).center();
        if !rotate_items && pivot.distance(center) <= EPS {
            return Err(CadError::geometry("객체가 겹칩니다. 배열 중심을 옮기거나 함께 회전하세요"));
        }
        let sets = (1..count).map(|i| {
            let m = Similarity::rotation(center, i as f64 * angle / steps as f64);
            if rotate_items { m } else { Similarity::translation(m.point(pivot) - pivot) }
        });
        self.array(&ids, sets)
    }
    fn transform(&mut self, ids: Vec<EntityId>, m: Similarity, copy: bool) -> Result<()> {
        for id in targets(ids)? {
            let e = self.editable(id)?.clone();
            let g = e.geometry.transform(&m);
            if copy {
                self.create(e.layer, e.construction, g);
            } else {
                self.replace(e, g);
            }
        }
        Ok(())
    }

    fn set_layer(&mut self, id: LayerId, edit: impl FnOnce(&mut Layer)) -> Result<()> {
        let before = layer(self.doc, id)?.clone();
        let mut after = before.clone();
        edit(&mut after);
        if before != after {
            self.changes.push(Change::Layer { before, after });
        }
        Ok(())
    }

    fn activate(&mut self, layer: LayerId) {
        let before = self.doc.active_layer;
        if before != Some(layer) {
            self.changes.push(Change::ActiveLayer { before, after: Some(layer) });
        }
    }

    fn add_layer(&mut self, name: &str, color: [u8; 3]) -> Result<()> {
        let name = layer_name(self.doc, name, None)?;
        let max = self.doc.layers().iter().map(|l| l.id).max().unwrap_or(0);
        let id = if max < i64::MAX as u64 {
            max + 1
        } else {
            (1..).find(|&id| self.doc.layer(id).is_none()).expect("레이어 수는 유한하다")
        };
        let layer =
            Layer { id, name, color, visible: true, locked: false, line_type: LineType::Continuous, extrudable: true };
        self.changes.push(Change::AddLayer { index: self.doc.layers().len(), layer });
        self.activate(id);
        Ok(())
    }

    fn delete_layer(&mut self, id: LayerId) -> Result<()> {
        let layer = layer(self.doc, id)?.clone();
        let rest = || self.doc.layers().iter().map(|l| l.id).filter(|&l| l != id);
        let active = self.doc.active_layer;
        let target = rest()
            .find(|&l| Some(l) == active)
            .or_else(|| rest().find(|&l| l == layers::OUTLINE))
            .or_else(|| rest().next())
            .ok_or_else(|| CadError::geometry("마지막 레이어는 삭제할 수 없습니다"))?;
        for e in self.doc.entities().filter(|e| e.layer == id) {
            let after = Entity { layer: target, ..e.clone() };
            self.changes.push(Change::Entity { before: Some(e.clone()), after: Some(after) });
        }
        if active == Some(id) {
            self.activate(target);
        }
        let index = self.doc.layers().iter().position(|l| l.id == id).expect("위에서 찾았다");
        self.changes.push(Change::RemoveLayer { index, layer });
        Ok(())
    }

    fn build(&mut self, command: Command) -> Result<()> {
        match command {
            Command::Draw { layer, geometry } => {
                let layer = layer
                    .or(self.doc.active_layer)
                    .ok_or_else(|| CadError::NotFound("활성 레이어가 없습니다".into()))?;
                open_layer(self.doc, layer)?;
                for g in geometry {
                    self.create(layer, false, g);
                }
            }
            Command::Replace { id, geometry } => {
                let e = self.editable(id)?.clone();
                let after = Entity { geometry, ..e.clone() };
                self.update(e, after);
            }
            Command::Move { ids, delta } => self.transform(ids, Similarity::translation(delta), false)?,
            Command::Copy { ids, delta } => self.transform(ids, Similarity::translation(delta), true)?,
            Command::Rotate { ids, center, angle } => {
                self.transform(ids, Similarity::rotation(center, angle), false)?
            }
            Command::Scale { ids, center, factor } => {
                if !(factor.is_finite() && factor > 0.0) {
                    return Err(CadError::geometry("배율은 양수여야 합니다"));
                }
                self.transform(ids, Similarity::scale(center, factor), false)?
            }
            Command::Mirror { ids, a, b, keep_original } => {
                let m = Similarity::mirror(a, b).ok_or_else(|| CadError::geometry("대칭축의 두 점이 같습니다"))?;
                self.transform(ids, m, keep_original)?
            }
            Command::Offset { id, distance, side } => {
                let e = self.editable(id)?.clone();
                let g = offset(&e.geometry, distance, side)?;
                self.create(e.layer, e.construction, g);
            }
            Command::Trim { id, pick } => {
                let e = self.editable(id)?.clone();
                let mut rest = trim(self.doc, &e, pick)?.into_iter();
                match rest.next() {
                    Some(first) => self.replace(e.clone(), first),
                    None => self.changes.push(Change::Entity { before: Some(e.clone()), after: None }),
                }
                for g in rest {
                    self.create(e.layer, e.construction, g);
                }
            }
            Command::Fillet { first, pick_first, second, pick_second, radius } => {
                check_fillet(radius)?;
                let a = self.editable(first)?.clone();
                if first == second {
                    let g = fillet_corner(&a.geometry, pick_first, pick_second, radius)?;
                    self.replace(a, g);
                } else {
                    let b = self.editable(second)?.clone();
                    let ([ga, gb], arc) = fillet_lines(&a.geometry, pick_first, &b.geometry, pick_second, radius)?;
                    self.create(a.layer, a.construction, Geometry::from_seg(&arc));
                    self.replace(a, ga);
                    self.replace(b, gb);
                }
            }
            Command::Extend { id, pick } => {
                let e = self.editable(id)?.clone();
                let g = extend(self.doc, id, pick)?.geometry;
                self.replace(e, g);
            }
            Command::Chamfer { first, pick_first, second, pick_second, distance } => {
                let a = self.editable(first)?.clone();
                if first == second {
                    let geometry = chamfer_corner(&a.geometry, pick_first, pick_second, distance)?;
                    if geometry != a.geometry {
                        self.replace(a, geometry);
                    }
                    return Ok(());
                }
                let b = self.editable(second)?.clone();
                let c = chamfer(&a.geometry, pick_first, &b.geometry, pick_second, distance)?;
                if let Some(link) = c.link {
                    self.create(a.layer, a.construction, link);
                }
                for (before, geometry) in [(a, c.first), (b, c.second)] {
                    let after = Entity { geometry, ..before.clone() };
                    self.update(before, after);
                }
            }
            Command::SetEntityLayer { ids, layer } => {
                open_layer(self.doc, layer)?;
                self.each(ids, |e| e.layer = layer)?;
            }
            Command::SetEntityConstruction { ids, construction } => {
                self.each(ids, |e| e.construction = construction)?
            }
            Command::RectangularArray { ids, rows, cols, dx, dy } => self.rectangular_array(ids, rows, cols, dx, dy)?,
            Command::PolarArray { ids, center, count, angle, rotate_items } => {
                self.polar_array(ids, center, count, angle, rotate_items)?
            }
            Command::Delete { mut ids } => {
                ids.sort_unstable();
                ids.dedup();
                if ids.is_empty() {
                    return Err(CadError::NotFound("삭제할 형상이 없습니다".into()));
                }
                for id in ids {
                    let before = Some(self.editable(id)?.clone());
                    self.changes.push(Change::Entity { before, after: None });
                }
            }
            Command::Explode { ids } => self.rebuild(plan_explode(self.doc, &ids)?)?,
            Command::Join { ids } => self.rebuild(plan_join(self.doc, &ids)?)?,
            Command::SetLayerVisible { layer, visible } => self.set_layer(layer, |l| l.visible = visible)?,
            Command::SetLayerLocked { layer, locked } => self.set_layer(layer, |l| l.locked = locked)?,
            Command::SetActiveLayer { layer } => {
                self::layer(self.doc, layer)?;
                self.activate(layer);
            }
            Command::AddLayer { name, color } => self.add_layer(&name, color)?,
            Command::UpdateLayer { layer, name, color, line_type, extrudable } => {
                // 없는 레이어면 이름보다 그 사실을 먼저 알린다.
                self::layer(self.doc, layer)?;
                let name = layer_name(self.doc, &name, Some(layer))?;
                self.set_layer(layer, |l| *l = Layer { name, color, line_type, extrudable, ..l.clone() })?;
            }
            Command::DeleteLayer { layer } => self.delete_layer(layer)?,
            Command::SetHeight { mm } => {
                check_height(mm)?;
                let before = self.doc.height_mm;
                if before != mm {
                    self.changes.push(Change::Height { before, after: mm });
                }
            }
        }
        Ok(())
    }
}

fn nearest_segment(segs: &[Seg], p: Vec2) -> Option<(usize, f64)> {
    segs.iter()
        .enumerate()
        .map(|(i, s)| (i, s.distance(p)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| (i, segs[i].closest_param(p)))
}

/// 시작점과 끝점만 바꾼 같은 지지선 위의 조각. 방향이 뒤집히면 `None`.
fn respan(seg: &Seg, from: Vec2, to: Vec2) -> Option<Seg> {
    match *seg {
        Seg::Line { a, b } => ((to - from).dot(b - a) > 0.0 && from.distance(to) > EPS).then(|| Seg::line(from, to)),
        Seg::Arc { center, radius, sweep, .. } => {
            let start = (from - center).to_angle();
            let sign = sweep.signum();
            let next = norm_angle(((to - center).to_angle() - start) * sign);
            let ok = next * radius > EPS && (next - sweep.abs()).abs() < std::f64::consts::PI;
            ok.then_some(Seg::Arc { center, radius, start, sweep: next * sign })
        }
    }
}

/// `side`가 있는 쪽으로 평행한 형상을 계산한다.
pub fn offset(g: &Geometry, distance: f64, side: Vec2) -> Result<Geometry> {
    if !(distance.is_finite() && distance > EPS) {
        return Err(CadError::geometry("옵셋 거리는 양수여야 합니다"));
    }
    if g.is_annotation() {
        return Err(CadError::geometry("치수와 문자는 옵셋할 수 없습니다"));
    }
    let gone = || CadError::geometry("옵셋 거리가 너무 커서 형상이 사라집니다");
    let segs = g.segments();
    let (i, t) = nearest_segment(&segs, side).ok_or_else(gone)?;
    let s = &segs[i];
    let to_left = if g.is_closed() {
        // 꼭짓점 근처에서도 안팎이 흔들리지 않도록 포함 관계로 판정한다.
        let mut ring = vec![];
        segs.iter().for_each(|s| s.flatten_into(1e-3, &mut ring));
        crate::extrude::point_in_ring(&ring, side) == (path_area(&segs) > 0.0)
    } else {
        cross(s.tangent_at(t), side - s.point_at(t)) >= 0.0
    };
    let d = if to_left { distance } else { -distance };

    if let Geometry::Rectangle { center, width, height, rotation } = *g {
        // 변은 반시계 순서이므로 왼쪽(+)이 안쪽이다.
        let (w, h) = (width - 2.0 * d, height - 2.0 * d);
        return if w > EPS && h > EPS {
            Ok(Geometry::Rectangle { center, width: w, height: h, rotation })
        } else {
            Err(gone())
        };
    }
    let moved: Vec<Seg> = segs.iter().map(|s| s.offset_left(d).ok_or_else(gone)).collect::<Result<_>>()?;
    if moved.len() == 1 {
        return Ok(Geometry::from_seg(&moved[0]));
    }
    let closed = g.is_closed();
    let n = moved.len();
    let joints = if closed { n } else { n - 1 };
    let mut starts: Vec<Vec2> = moved.iter().map(Seg::start).collect();
    let mut ends: Vec<Vec2> = moved.iter().map(Seg::end).collect();
    for i in 0..joints {
        let j = (i + 1) % n;
        let mid = (ends[i] + starts[j]) * 0.5;
        let joint = if ends[i].distance(starts[j]) < 1e-6 {
            mid
        } else {
            moved[i]
                .support_intersect(&moved[j])
                .into_iter()
                .min_by(|a, b| a.distance(mid).total_cmp(&b.distance(mid)))
                .ok_or_else(gone)?
        };
        ends[i] = joint;
        starts[j] = joint;
    }
    let result: Vec<Seg> =
        (0..n).map(|i| respan(&moved[i], starts[i], ends[i]).ok_or_else(gone)).collect::<Result<_>>()?;
    for i in 0..n {
        for j in i + 1..n {
            let adjacent = j == i + 1 || (closed && i == 0 && j == n - 1);
            let shared =
                |p: &Vec2| adjacent && [starts[i], ends[i], starts[j], ends[j]].iter().any(|q| q.distance(*p) < 1e-6);
            if result[i].intersect(&result[j]).iter().any(|p| !shared(p)) {
                return Err(gone());
            }
        }
    }
    Ok(Geometry::from_path(&result, closed))
}

/// 경로 매개변수(조각 번호 + 조각 내 비율) 구간을 잘라 낸다. `u1`은 닫힌 경로에서 n을 넘을 수 있다.
fn extract(segs: &[Seg], u0: f64, u1: f64) -> Vec<Seg> {
    let n = segs.len();
    let mut out: Vec<Seg> = vec![];
    let mut i = u0.floor() as usize;
    while (i as f64) < u1 {
        let (t0, t1) = ((u0 - i as f64).max(0.0), (u1 - i as f64).min(1.0));
        let piece = segs[i % n].sub(t0, t1);
        if piece.length() > EPS {
            // 원의 이음매(0°)를 지나는 구간은 하나의 호로 합친다.
            match (out.last_mut(), piece) {
                (Some(Seg::Arc { sweep, .. }), Seg::Arc { sweep: more, .. }) if n == 1 => *sweep += more,
                _ => out.push(piece),
            }
        }
        i += 1;
    }
    out
}

fn trim(doc: &Document, target: &Entity, pick: Vec2) -> Result<Vec<Geometry>> {
    let g = &target.geometry;
    if g.is_annotation() {
        return Err(CadError::geometry("치수와 문자는 자를 수 없습니다"));
    }
    let segs = g.segments();
    let n = segs.len() as f64;
    let mut cuts: Vec<f64> = vec![];
    for other in doc.query(g.bbox().inflate(EPS)) {
        if other.id == target.id || other.geometry.is_annotation() || !doc.is_visible(other) {
            continue;
        }
        for o in other.geometry.segments() {
            for (i, s) in segs.iter().enumerate() {
                cuts.extend(s.intersect(&o).into_iter().map(|p| i as f64 + s.closest_param(p)));
            }
        }
    }
    let scale = g.segments().iter().map(Seg::length).fold(f64::INFINITY, f64::min).max(EPS);
    let tol = (10.0 * EPS / scale).min(1e-3);
    let closed = g.is_closed();
    if closed {
        for c in &mut cuts {
            *c = c.rem_euclid(n);
        }
    } else {
        cuts.retain(|&c| c > tol && c < n - tol);
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < tol);
    if closed && cuts.len() > 1 && cuts[0] + n - cuts[cuts.len() - 1] < tol {
        cuts.pop();
    }
    if cuts.len() < if closed { 2 } else { 1 } {
        return Err(CadError::geometry("자를 경계가 되는 교차점이 없습니다"));
    }
    let (i, t) = nearest_segment(&segs, pick).expect("검증된 형상은 조각을 하나 이상 가진다");
    let u = i as f64 + t;
    let below = cuts.iter().copied().rfind(|&c| c <= u);
    let above = cuts.iter().copied().find(|&c| c > u);
    let spans = if closed {
        let lo = below.unwrap_or(cuts[cuts.len() - 1] - n);
        let hi = above.unwrap_or(cuts[0] + n);
        let from = hi.rem_euclid(n);
        vec![(from, from + n - (hi - lo))]
    } else {
        [below.map(|c| (0.0, c)), above.map(|c| (c, n))].into_iter().flatten().collect()
    };
    Ok(spans
        .into_iter()
        .map(|(a, b)| extract(&segs, a, b))
        .filter(|p| !p.is_empty())
        .map(|p| if p.len() == 1 { Geometry::from_seg(&p[0]) } else { Geometry::from_path(&p, false) })
        .collect())
}

/// 연장 결과. 미리보기와 편집이 함께 쓴다.
#[derive(Debug, Clone, PartialEq)]
pub struct Extension {
    pub geometry: Geometry,
    /// 원래 끝에서 만난 경계까지 새로 생기는 부분.
    pub added: Seg,
}

const NO_BOUNDARY: &str = "연장할 방향에 경계가 없습니다";

/// `pick`과 가까운 끝을 처음 만나는 경계까지 늘인 형상. 잠긴 레이어의 형상도 경계로는 쓴다.
pub fn extend(doc: &Document, id: EntityId, pick: Vec2) -> Result<Extension> {
    let target = doc.entity(id).ok_or_else(|| CadError::NotFound(format!("형상 {id}을(를) 찾을 수 없습니다")))?;
    let g = &target.geometry;
    if g.is_annotation() || g.is_closed() {
        return Err(CadError::geometry("열린 선·호·폴리선만 연장할 수 있습니다"));
    }
    let segs = g.segments();
    let (Some(first), Some(last)) = (segs.first(), segs.last()) else {
        return Err(CadError::geometry(NO_BOUNDARY));
    };
    let at_end = pick.distance_squared(last.end()) <= pick.distance_squared(first.start());
    // 늘일 끝이 항상 진행 방향의 끝이 되도록 뒤집어 본다.
    let edge = if at_end { *last } else { first.reversed() };
    let (from, dir) = (edge.end(), edge.tangent_at(1.0));
    let area = match edge {
        Seg::Line { .. } => {
            let reach = |d: f64| if d == 0.0 { 0.0 } else { d.signum() * f64::INFINITY };
            Aabb::from_points([from, Vec2::new(from.x + reach(dir.x), from.y + reach(dir.y))])
        }
        Seg::Arc { center, radius, .. } => Aabb::around(center, radius),
    };
    // 원래 끝에서 진행 방향으로 잰 거리. 뒤쪽이거나 끝과 같은 점이면 `None`.
    let ahead = |p: Vec2| match edge {
        Seg::Line { .. } => Some((p - from).dot(dir)).filter(|&t| t > EPS),
        Seg::Arc { center, radius, start, sweep } => {
            let turn = norm_angle(((p - center).to_angle() - start - sweep) * sweep.signum());
            Some(turn * radius).filter(|&t| t > EPS && (TAU - turn) * radius > EPS)
        }
    };
    let (reach, p) = doc
        .query(area.inflate(EPS))
        .into_iter()
        .filter(|o| o.id != id && !o.geometry.is_annotation() && doc.is_visible(o))
        .flat_map(|o| o.geometry.segments())
        .flat_map(|s| edge.support_intersect(&s).into_iter().filter(move |&p| s.distance(p) <= EPS))
        .filter_map(|p| Some((ahead(p)?, p)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .ok_or_else(|| CadError::geometry(NO_BOUNDARY))?;
    let (longer, added) = match edge {
        Seg::Line { a, .. } => (Seg::line(a, p), Seg::line(from, p)),
        Seg::Arc { center, radius, start, sweep } => {
            let more = reach / radius * sweep.signum();
            if (TAU - (sweep + more).abs()) * radius <= EPS {
                return Err(CadError::geometry("호를 한 바퀴 이상 연장할 수 없습니다"));
            }
            let arc = |start, sweep| Seg::Arc { center, radius, start, sweep };
            (arc(start, sweep + more), arc(start + sweep, more))
        }
    };
    let geometry = match g {
        Geometry::Polyline { vertices, closed } => {
            let mut vertices = vertices.clone();
            let n = vertices.len();
            // 늘어난 구간의 끝점과 bulge만 바꾸고 나머지 정점은 그대로 둔다.
            if at_end {
                vertices[n - 1].point = p;
                vertices[n - 2].bulge = longer.bulge();
            } else {
                vertices[0] = PolyVertex { point: p, bulge: longer.reversed().bulge() };
            }
            Geometry::Polyline { vertices, closed: *closed }
        }
        _ => Geometry::from_seg(&if at_end { longer } else { longer.reversed() }),
    };
    Ok(Extension { geometry, added })
}

/// 모따기 결과. 미리보기와 편집이 함께 쓴다.
#[derive(Debug, Clone, PartialEq)]
pub struct ChamferResult {
    pub first: Geometry,
    pub second: Geometry,
    /// 두 선이 새로 끝나는 점. 거리가 0이면 둘 다 교점이다.
    pub cuts: [Vec2; 2],
    pub link: Option<Geometry>,
}

/// 모서리를 편집하면 새로 생길 부분. 원본은 담지 않는다.
#[derive(Debug, Clone, PartialEq)]
pub struct CornerPreview {
    /// 두 변을 잇는 선이나 호. 모따기 거리가 0이면 `None`.
    pub link: Option<Geometry>,
    /// 절단점이나 접점. 모따기 거리가 0이면 교점 하나뿐이다.
    pub points: Vec<Vec2>,
}

const NOT_ADJACENT: &str = "이웃한 두 직선 변을 선택하세요";
const PARALLEL: &str = "평행한 변은 연결할 수 없습니다";
const CHAMFER_TOO_BIG: &str = "선 길이보다 짧은 거리를 입력하세요";
const FILLET_TOO_BIG: &str = "반지름을 줄이세요";

fn check_chamfer(distance: f64) -> Result<()> {
    if distance.is_finite() && distance >= 0.0 {
        Ok(())
    } else {
        Err(CadError::geometry("모따기 거리는 0 이상이어야 합니다"))
    }
}

fn check_fillet(radius: f64) -> Result<()> {
    if radius.is_finite() && radius > EPS {
        Ok(())
    } else {
        Err(CadError::geometry("반지름은 0보다 커야 합니다"))
    }
}

/// 두 단위 방향이 이루는 각의 절반. 평행하거나 일직선이면 오류다.
fn half_angle(d1: Vec2, d2: Vec2) -> Result<f64> {
    let half = d1.angle_to(d2).abs() * 0.5;
    if (1e-6..=std::f64::consts::FRAC_PI_2 - 1e-6).contains(&half) {
        Ok(half)
    } else {
        Err(CadError::geometry(PARALLEL))
    }
}

/// 서로 다른 두 직선의 모따기.
pub fn chamfer(ga: &Geometry, pick_a: Vec2, gb: &Geometry, pick_b: Vec2, distance: f64) -> Result<ChamferResult> {
    check_chamfer(distance)?;
    let (&Geometry::Line { a: a0, b: a1 }, &Geometry::Line { a: b0, b: b1 }) = (ga, gb) else {
        return Err(CadError::geometry(NOT_ADJACENT));
    };
    let corner = Corner::new((a0, a1), pick_a, (b0, b1), pick_b)?;
    half_angle(corner.da, corner.db)?;
    let short = || CadError::geometry(CHAMFER_TOO_BIG);
    let first = corner.cut((a0, a1), corner.da, distance).ok_or_else(short)?;
    let second = corner.cut((b0, b1), corner.db, distance).ok_or_else(short)?;
    let cuts = [corner.p + corner.da * distance, corner.p + corner.db * distance];
    let link = (distance > 0.0).then_some(Geometry::Line { a: cuts[0], b: cuts[1] });
    Ok(ChamferResult { first, second, cuts, link })
}

/// 사각형이나 폴리선의 이웃한 두 직선 변을 모따기한다. 거리가 0이면 검사만 하고 원래 형상을 그대로 돌려준다.
pub fn chamfer_corner(g: &Geometry, pick_a: Vec2, pick_b: Vec2, distance: f64) -> Result<Geometry> {
    check_chamfer(distance)?;
    let corner = OutlineCorner::find(g, pick_a, pick_b)?;
    let [u, v] = corner.chamfer(distance)?;
    if distance == 0.0 { Ok(g.clone()) } else { corner.replace(g, u, 0.0, v) }
}

/// 모따기로 생길 선과 절단점. `second`가 `None`이면 두 선택점이 모두 `first`의 변이다.
pub fn preview_chamfer(
    first: &Geometry,
    pick_first: Vec2,
    second: Option<&Geometry>,
    pick_second: Vec2,
    distance: f64,
) -> Result<CornerPreview> {
    let (cuts, link) = if let Some(second) = second {
        let c = chamfer(first, pick_first, second, pick_second, distance)?;
        c.first.validate()?;
        c.second.validate()?;
        (c.cuts, c.link)
    } else {
        check_chamfer(distance)?;
        let cuts = OutlineCorner::find(first, pick_first, pick_second)?.chamfer(distance)?;
        (cuts, (distance > 0.0).then_some(Geometry::Line { a: cuts[0], b: cuts[1] }))
    };
    let Some(link) = link else { return Ok(CornerPreview { link: None, points: vec![cuts[0]] }) };
    link.validate()?;
    Ok(CornerPreview { link: Some(link), points: cuts.to_vec() })
}

/// 모깎기로 생길 호와 접점. `second`가 `None`이면 두 선택점이 모두 `first`의 변이다.
pub fn preview_fillet(
    first: &Geometry,
    pick_first: Vec2,
    second: Option<&Geometry>,
    pick_second: Vec2,
    radius: f64,
) -> Result<CornerPreview> {
    check_fillet(radius)?;
    let arc = if let Some(second) = second {
        let (ends, arc) = fillet_lines(first, pick_first, second, pick_second, radius)?;
        ends.iter().try_for_each(Geometry::validate)?;
        arc
    } else {
        OutlineCorner::find(first, pick_first, pick_second)?.fillet(radius)?
    };
    let link = Geometry::from_seg(&arc);
    link.validate()?;
    Ok(CornerPreview { link: Some(link), points: vec![arc.start(), arc.end()] })
}

/// 두 직선의 연장이 만나는 점과 `pick` 쪽으로 남길 방향.
struct Corner {
    p: Vec2,
    da: Vec2,
    db: Vec2,
}

impl Corner {
    fn new(a: (Vec2, Vec2), pick_a: Vec2, b: (Vec2, Vec2), pick_b: Vec2) -> Result<Self> {
        let p = Seg::line(a.0, a.1).support_intersect(&Seg::line(b.0, b.1));
        let p = *p.first().ok_or_else(|| CadError::geometry(PARALLEL))?;
        let toward = |(from, to): (Vec2, Vec2), pick: Vec2| {
            let d = (to - from).normalize();
            if (pick - p).dot(d) >= 0.0 { d } else { -d }
        };
        Ok(Self { p, da: toward(a, pick_a), db: toward(b, pick_b) })
    }
    /// 남길 방향의 먼 끝은 두고 가까운 끝을 교점에서 `t`만큼 떨어진 점으로 옮긴다. 선이 그보다 짧으면 `None`.
    fn cut(&self, (a, b): (Vec2, Vec2), d: Vec2, t: f64) -> Option<Geometry> {
        let far_is_b = (b - self.p).dot(d) >= (a - self.p).dot(d);
        let (near, far) = if far_is_b { (a, b) } else { (b, a) };
        if (far - self.p).dot(d) <= t + EPS {
            return None;
        }
        // 이미 그 자리에 있는 끝은 반올림 오차로 바뀐 것처럼 보이지 않게 그대로 쓴다.
        let cut = Some(self.p + d * t).filter(|c| c.distance(near) > 1e-9).unwrap_or(near);
        Some(if far_is_b { Geometry::Line { a: cut, b } } else { Geometry::Line { a, b: cut } })
    }
}

/// 한 외곽선에서 이웃한 두 직선 변이 만나는 꼭짓점. 방향은 꼭짓점에서 바깥 끝을 향한다.
struct OutlineCorner {
    /// 진행 방향으로 둘째 변이 시작하는 정점 번호.
    vertex: usize,
    p: Vec2,
    before: Vec2,
    after: Vec2,
    /// 두 변 중 짧은 쪽의 길이.
    reach: f64,
}

impl OutlineCorner {
    /// 선택 순서와 관계없이 경로 진행 순서로 맞춘다. 가장 가까운 변이 곡선이면 옆의 직선으로 대신하지 않는다.
    fn find(g: &Geometry, pick_a: Vec2, pick_b: Vec2) -> Result<Self> {
        let refused = || CadError::geometry(NOT_ADJACENT);
        if !matches!(g, Geometry::Polyline { .. } | Geometry::Rectangle { .. })
            || !(pick_a.is_finite() && pick_b.is_finite())
        {
            return Err(refused());
        }
        let (segs, closed) = (g.segments(), g.is_closed());
        let n = segs.len();
        if n < 2 {
            return Err(refused());
        }
        let (i, _) = nearest_segment(&segs, pick_a).ok_or_else(refused)?;
        let (j, _) = nearest_segment(&segs, pick_b).ok_or_else(refused)?;
        let follows = |i: usize, j: usize| (i + 1) % n == j && (closed || j != 0);
        let (i, j) = if follows(i, j) {
            (i, j)
        } else if follows(j, i) {
            (j, i)
        } else {
            return Err(refused());
        };
        let (Seg::Line { a, b: p }, Seg::Line { b, .. }) = (segs[i], segs[j]) else { return Err(refused()) };
        let (da, db) = (a - p, b - p);
        let (la, lb) = (da.length(), db.length());
        if !(p.is_finite() && la.is_finite() && lb.is_finite() && la > EPS && lb > EPS) {
            return Err(refused());
        }
        let (before, after) = (da / la, db / lb);
        half_angle(before, after)?;
        Ok(Self { vertex: j, p, before, after, reach: la.min(lb) })
    }
    fn chamfer(&self, distance: f64) -> Result<[Vec2; 2]> {
        if distance + EPS >= self.reach {
            return Err(CadError::geometry(CHAMFER_TOO_BIG));
        }
        Ok([self.p + self.before * distance, self.p + self.after * distance])
    }
    fn fillet(&self, radius: f64) -> Result<Seg> {
        let (tangent, arc) = fillet_arc(self.p, self.before, self.after, radius)?;
        if tangent + EPS >= self.reach { Err(CadError::geometry(FILLET_TOO_BIG)) } else { Ok(arc) }
    }
    /// 공통 꼭짓점을 `u`, `v`로 바꾸고 그 사이를 `bulge`로 잇는다. 나머지 정점은 그대로 둔다.
    fn replace(&self, g: &Geometry, u: Vec2, bulge: f64, v: Vec2) -> Result<Geometry> {
        let (mut vertices, closed) = match g {
            Geometry::Polyline { vertices, closed } => (vertices.clone(), *closed),
            _ => match Geometry::from_path(&g.segments(), true) {
                Geometry::Polyline { vertices, closed } => (vertices, closed),
                _ => unreachable!("from_path는 항상 폴리선을 만든다"),
            },
        };
        vertices[self.vertex] = PolyVertex { point: v, bulge: 0.0 };
        vertices.insert(self.vertex, PolyVertex { point: u, bulge });
        let result = Geometry::Polyline { vertices, closed };
        result.validate()?;
        Ok(result)
    }
}

/// 꼭짓점 `p`에서 단위 방향 `d1`, `d2`로 뻗은 두 변의 모깎기: (접선 길이, 접점1→접점2 호).
fn fillet_arc(p: Vec2, d1: Vec2, d2: Vec2, radius: f64) -> Result<(f64, Seg)> {
    let half = half_angle(d1, d2)?;
    let tangent = radius / half.tan();
    let center = p + (d1 + d2).normalize() * (radius / half.sin());
    let start = (p + d1 * tangent - center).to_angle();
    let end = (p + d2 * tangent - center).to_angle();
    let mut sweep = norm_angle(end - start);
    if sweep > std::f64::consts::PI {
        sweep -= std::f64::consts::TAU;
    }
    Ok((tangent, Seg::Arc { center, radius, start, sweep }))
}

/// 잘린 두 직선과 첫 직선에서 둘째 직선으로 가는 호.
fn fillet_lines(ga: &Geometry, pick_a: Vec2, gb: &Geometry, pick_b: Vec2, radius: f64) -> Result<([Geometry; 2], Seg)> {
    let (&Geometry::Line { a: a0, b: a1 }, &Geometry::Line { a: b0, b: b1 }) = (ga, gb) else {
        return Err(CadError::geometry(NOT_ADJACENT));
    };
    let corner = Corner::new((a0, a1), pick_a, (b0, b1), pick_b)?;
    let (t, arc) = fillet_arc(corner.p, corner.da, corner.db, radius)?;
    let cut = |line, d| corner.cut(line, d, t).ok_or_else(|| CadError::geometry(FILLET_TOO_BIG));
    Ok(([cut((a0, a1), corner.da)?, cut((b0, b1), corner.db)?], arc))
}

fn fillet_corner(g: &Geometry, pick_a: Vec2, pick_b: Vec2, radius: f64) -> Result<Geometry> {
    let corner = OutlineCorner::find(g, pick_a, pick_b)?;
    let arc = corner.fillet(radius)?;
    corner.replace(g, arc.start(), arc.bulge(), arc.end())
}
