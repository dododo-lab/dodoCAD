//! 가역 델타 기반 Undo/Redo. 바뀐 항목만 저장하며 최근 [`MAX_HISTORY`]건까지 되돌릴 수 있다.

use crate::{Document, Entity, EntityId, Layer, LayerId};
use std::collections::VecDeque;

/// 되돌릴 수 있는 이력의 상한. 넘치면 가장 오래된 것부터 버린다.
const MAX_HISTORY: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Change {
    Entity { before: Option<Entity>, after: Option<Entity> },
    Layer { before: Layer, after: Layer },
    AddLayer { index: usize, layer: Layer },
    RemoveLayer { index: usize, layer: Layer },
    ActiveLayer { before: Option<LayerId>, after: Option<LayerId> },
    Height { before: f64, after: f64 },
}

impl Change {
    fn apply(&self, doc: &mut Document, forward: bool) {
        match self {
            Self::Entity { before, after } => {
                let (old, new) = if forward { (before, after) } else { (after, before) };
                match new {
                    Some(e) => doc.put(e.clone()),
                    None => {
                        if let Some(e) = old {
                            doc.take(e.id);
                        }
                    }
                }
            }
            Self::Layer { before, after } => {
                let target = if forward { after } else { before };
                doc.edit_layers(|layers| {
                    if let Some(l) = layers.iter_mut().find(|l| l.id == target.id) {
                        *l = target.clone();
                    }
                });
            }
            Self::AddLayer { index, layer } => put_layer(doc, *index, layer, forward),
            Self::RemoveLayer { index, layer } => put_layer(doc, *index, layer, !forward),
            Self::ActiveLayer { before, after } => {
                doc.active_layer = if forward { *after } else { *before };
            }
            Self::Height { before, after } => {
                doc.height_mm = if forward { *after } else { *before };
            }
        }
    }
}

/// 이력이 가리키는 자리가 목록을 벗어나도 패닉하지 않는다.
fn put_layer(doc: &mut Document, index: usize, layer: &Layer, present: bool) {
    doc.edit_layers(|layers| {
        if present {
            layers.insert(index.min(layers.len()), layer.clone());
        } else if index < layers.len() {
            layers.remove(index);
        }
    });
}

/// 명령 전과 후의 선택.
type SelectionSwap = (Vec<EntityId>, Vec<EntityId>);

#[derive(Debug, Clone)]
struct Transaction {
    serial: u64,
    changes: Vec<Change>,
    /// 원본을 새 형상으로 바꾸는 명령만 남긴다. 나머지는 지금 선택을 그대로 둔다.
    selection: Option<SelectionSwap>,
}

#[derive(Debug, Clone, Default)]
pub struct History {
    undo: VecDeque<Transaction>,
    redo: Vec<Transaction>,
    /// 커밋과 병합 때만 늘고 다시 쓰지 않는다.
    last_serial: u64,
    /// 만료된 마지막 이력의 번호. 더 되돌릴 수 없는 상태의 위치다.
    base_serial: u64,
}

impl History {
    /// 변경을 문서에 적용하고 하나의 이력으로 기록한다. redo 분기는 이때만 지운다.
    pub(crate) fn commit(&mut self, doc: &mut Document, changes: Vec<Change>, selection: Option<SelectionSwap>) {
        if changes.is_empty() {
            return;
        }
        for c in &changes {
            c.apply(doc, true);
        }
        self.last_serial += 1;
        self.undo.push_back(Transaction { serial: self.last_serial, changes, selection });
        self.redo.clear();
        if self.undo.len() > MAX_HISTORY
            && let Some(expired) = self.undo.pop_front()
        {
            self.base_serial = expired.serial;
        }
    }

    /// 직전 이력이 높이 변경 하나뿐이면 같은 이력에 합친다(슬라이더 드래그).
    pub(crate) fn merge_height(&mut self, doc: &mut Document, value: f64) -> bool {
        if !self.redo.is_empty() {
            return false;
        }
        let Some(t) = self.undo.back_mut() else { return false };
        let [Change::Height { after, .. }] = t.changes.as_mut_slice() else { return false };
        *after = value;
        doc.height_mm = value;
        self.last_serial += 1;
        t.serial = self.last_serial;
        true
    }

    /// 선택을 남긴 이력이면 `selection`도 그때의 선택으로 바꾼다.
    pub(crate) fn undo(&mut self, doc: &mut Document, selection: &mut Vec<EntityId>) -> bool {
        let Some(t) = self.undo.pop_back() else { return false };
        for c in t.changes.iter().rev() {
            c.apply(doc, false);
        }
        if let Some((before, _)) = &t.selection {
            selection.clone_from(before);
        }
        self.redo.push(t);
        true
    }

    pub(crate) fn redo(&mut self, doc: &mut Document, selection: &mut Vec<EntityId>) -> bool {
        let Some(t) = self.redo.pop() else { return false };
        for c in &t.changes {
            c.apply(doc, true);
        }
        if let Some((_, after)) = &t.selection {
            selection.clone_from(after);
        }
        self.undo.push_back(t);
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    /// 현재 문서 상태를 가리키는 식별자. 이력을 되돌려 같은 상태가 되면 같은 값이 된다.
    pub fn position(&self) -> u64 {
        self.undo.back().map_or(self.base_serial, |t| t.serial)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    /// 목록을 벗어난 번호는 끝에 더하거나 무시하고, 정상 번호는 원래 순서로 되돌린다.
    #[test]
    fn layer_changes_never_index_out_of_bounds() {
        let layer = sample::bracket().layers()[0].clone();
        for start in [0, 3] {
            for index in [start, start + 1, usize::MAX] {
                let mut doc = sample::bracket();
                doc.edit_layers(|l| l.truncate(start));
                let before = doc.layers().to_vec();
                let added = Change::AddLayer { index, layer: layer.clone() };
                let removed = Change::RemoveLayer { index, layer: layer.clone() };
                added.apply(&mut doc, false);
                removed.apply(&mut doc, true);
                assert_eq!(doc.layers(), before, "지울 것이 없으면 그대로다");
                added.apply(&mut doc, true);
                removed.apply(&mut doc, false);
                assert_eq!(doc.layers().len(), start + 2);
                assert_eq!(doc.layers()[..start], before);
            }
        }
        let mut doc = sample::bracket();
        let before = doc.layers().to_vec();
        for index in [0, 4, before.len() - 1] {
            let removed = Change::RemoveLayer { index, layer: before[index].clone() };
            removed.apply(&mut doc, true);
            assert_eq!(doc.layers().len(), before.len() - 1);
            removed.apply(&mut doc, false);
            assert_eq!(doc.layers(), before);
        }
    }
}
