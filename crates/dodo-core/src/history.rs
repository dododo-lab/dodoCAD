//! 가역 델타 기반 Undo/Redo. 횟수 상한이 없고 바뀐 항목만 저장한다.

use crate::{Document, Entity, Layer, LayerId};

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

fn put_layer(doc: &mut Document, index: usize, layer: &Layer, present: bool) {
    doc.edit_layers(|layers| {
        if present {
            layers.insert(index, layer.clone());
        } else {
            layers.remove(index);
        }
    });
}

#[derive(Debug, Clone)]
struct Transaction {
    serial: u64,
    changes: Vec<Change>,
}

#[derive(Debug, Clone, Default)]
pub struct History {
    undo: Vec<Transaction>,
    redo: Vec<Transaction>,
    last_serial: u64,
}

impl History {
    /// 변경을 문서에 적용하고 하나의 이력으로 기록한다. redo 분기는 이때만 지운다.
    pub(crate) fn commit(&mut self, doc: &mut Document, changes: Vec<Change>) {
        if changes.is_empty() {
            return;
        }
        for c in &changes {
            c.apply(doc, true);
        }
        self.last_serial += 1;
        self.undo.push(Transaction { serial: self.last_serial, changes });
        self.redo.clear();
    }

    /// 직전 이력이 높이 변경 하나뿐이면 같은 이력에 합친다(슬라이더 드래그).
    pub(crate) fn merge_height(&mut self, doc: &mut Document, value: f64) -> bool {
        if !self.redo.is_empty() {
            return false;
        }
        let Some(t) = self.undo.last_mut() else { return false };
        let [Change::Height { after, .. }] = t.changes.as_mut_slice() else { return false };
        *after = value;
        doc.height_mm = value;
        self.last_serial += 1;
        t.serial = self.last_serial;
        true
    }

    pub(crate) fn undo(&mut self, doc: &mut Document) -> bool {
        let Some(t) = self.undo.pop() else { return false };
        for c in t.changes.iter().rev() {
            c.apply(doc, false);
        }
        self.redo.push(t);
        true
    }

    pub(crate) fn redo(&mut self, doc: &mut Document) -> bool {
        let Some(t) = self.redo.pop() else { return false };
        for c in &t.changes {
            c.apply(doc, true);
        }
        self.undo.push(t);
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
        self.undo.last().map_or(0, |t| t.serial)
    }
}
