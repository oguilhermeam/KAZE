use super::*;
use std::collections::VecDeque;
#[derive(Default)]
pub struct History {
    base: Scene,
    undo: VecDeque<(u64, Scene)>,
    redo: Vec<(u64, Scene)>,
    pub rev: u64,
    pub saved: u64,
}
impl History {
    pub fn init(&mut self, b: &Scene) {
        self.base = b.clone()
    }
    pub fn changed(&self, b: &Scene) -> bool {
        self.base.items.len() != b.items.len()
            || self.base.cables != b.cables
            || self
                .base
                .items
                .iter()
                .zip(&b.items)
                .any(|(a, b)| !Arc::ptr_eq(a, b))
    }
    pub fn can(&self, redo: bool) -> bool {
        if redo {
            !self.redo.is_empty()
        } else {
            !self.undo.is_empty()
        }
    }
}
impl Tab {
    // Um comando troca estados imutáveis. Arc compartilha itens intactos e
    // originais. A transação só fecha ao soltar o mouse ou concluir a edição.
    pub fn commit(&mut self) {
        let h = &mut self.hist;
        if h.changed(&self.scene) {
            h.undo
                .push_back((h.rev, std::mem::replace(&mut h.base, self.scene.clone())));
            if h.undo.len() > 200 {
                h.undo.pop_front();
            }
            h.rev = id();
            h.redo.clear();
        }
        self.dirty = h.rev != h.saved;
    }
    pub fn travel(&mut self, redo: bool) {
        self.commit();
        let h = &mut self.hist;
        let entry = if redo {
            h.redo.pop()
        } else {
            h.undo.pop_back()
        };
        if let Some((rev, b)) = entry {
            let back = (h.rev, std::mem::replace(&mut self.scene, b));
            if redo {
                h.undo.push_back(back)
            } else {
                h.redo.push(back)
            }
            h.rev = rev;
            h.init(&self.scene);
            self.dirty = h.rev != h.saved;
            self.sel.clear();
            self.wire = None;
            self.drag = None;
            self.edit = None;
        }
    }
    fn subset(&self) -> Scene {
        Scene {
            items: self
                .scene
                .items
                .iter()
                .filter(|i| self.sel.contains(&i.id))
                .cloned()
                .collect(),
            cables: self
                .scene
                .cables
                .iter()
                .filter(|w| self.sel.contains(&w.from_id) && self.sel.contains(&w.to_id))
                .cloned()
                .collect(),
        }
    }
    pub fn insert(&mut self, b: &Scene, p: Option<Pos2>) {
        if b.items.is_empty() {
            return;
        }
        let bounds = b.items.iter().fold(Rect::NOTHING, |a, i| a.union(i.rect()));
        let d = p.map(|p| p - bounds.center()).unwrap_or(Vec2::splat(24.));
        let mut ids = HashMap::new();
        self.sel.clear();
        self.wire = None;
        for i in &b.items {
            let mut j = (**i).clone();
            j.id = id();
            ids.insert(i.id, j.id);
            self.sel.insert(j.id);
            j.x += d.x;
            j.y += d.y;
            self.scene.items.push(Arc::new(j))
        }
        for w in &b.cables {
            self.scene.cables.push(Cable {
                id: id(),
                from_id: ids[&w.from_id],
                to_id: ids[&w.to_id],
                ..w.clone()
            })
        }
        self.scene.items.sort_by_key(|i| i.z);
        self.dirty = true;
    }
    pub fn shortcuts(&mut self, c: &Context, clip: &mut Scene) {
        let (copy, cut, all, dup, step) = c.input(|i| {
            let ctrl = i.modifiers.ctrl;
            let key = |k| i.key_pressed(k);
            let axis = |a, b| key(a) as i32 as f32 - key(b) as i32 as f32;
            (
                i.events.contains(&Event::Copy),
                i.events.contains(&Event::Cut),
                ctrl && key(Key::A),
                ctrl && key(Key::D),
                vec2(
                    axis(Key::ArrowRight, Key::ArrowLeft),
                    axis(Key::ArrowDown, Key::ArrowUp),
                ) * if i.modifiers.shift { 10. } else { 1. },
            )
        });
        if all {
            self.wire = None;
            self.sel = self.scene.items.iter().map(|i| i.id).collect()
        }
        if dup {
            self.insert(&self.subset(), None)
        }
        if (copy || cut) && !self.sel.is_empty() {
            *clip = self.subset();
            c.copy_text(format!("KAZE:{}", std::process::id()));
            if cut {
                self.remove_selected()
            }
        }
        if step != Vec2::ZERO {
            for i in &mut self.scene.items {
                if self.sel.contains(&i.id) {
                    let i = Arc::make_mut(i);
                    i.x += step.x;
                    i.y += step.y;
                    self.dirty = true
                }
            }
        }
    }
}
