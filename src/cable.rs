use super::*;
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Cable {
    pub id: u64,
    pub from_id: u64,
    pub from_side: usize,
    pub to_id: u64,
    pub to_side: usize,
    pub color: [u8; 3],
    pub arrow: u8,
    pub label: String,
}
pub const DIR: [Vec2; 4] = [Vec2::UP, Vec2::RIGHT, Vec2::DOWN, Vec2::LEFT];
pub fn pins(b: Rect) -> [Pos2; 4] {
    [
        b.center_top(),
        b.right_center(),
        b.center_bottom(),
        b.left_center(),
    ]
}
pub fn nearest(b: Rect, p: Pos2) -> usize {
    let a = pins(b);
    (0..4)
        .min_by(|&x, &y| a[x].distance(p).total_cmp(&a[y].distance(p)))
        .unwrap()
}
// As tangentes da cúbica são normais aos lados dos dois itens.
pub fn controls(a: Pos2, s: usize, b: Pos2, t: usize) -> [Pos2; 4] {
    let d = (a.distance(b) * 0.4).max(40.);
    [a, a + DIR[s] * d, b + DIR[t] * d, b]
}
pub fn sample([a, b, c, d]: [Pos2; 4], t: f32) -> Pos2 {
    let u = 1. - t;
    a + (b - a) * (3. * t * u * u) + (c - a) * (3. * u * t * t) + (d - a) * (t * t * t)
}
pub fn near(points: [Pos2; 4], p: Pos2) -> bool {
    let mut a = points[0];
    for j in 1..=32 {
        let b = sample(points, j as f32 / 32.);
        let v = b - a;
        if (a + v * ((p - a).dot(v) / v.length_sq().max(0.00001)).clamp(0., 1.)).distance(p) <= 6. {
            return true;
        }
        a = b
    }
    false
}
pub fn curve(g: &Painter, v: [Pos2; 4], col: Color32) {
    g.add(egui::epaint::CubicBezierShape::from_points_stroke(
        v,
        false,
        Color32::TRANSPARENT,
        (2., col),
    ));
}
impl Tab {
    pub fn wires(
        &mut self,
        g: &Painter,
        r: Rect,
        p: Pos2,
        hit: Option<u64>,
        press: bool,
        inside: bool,
    ) -> bool {
        let c = g.ctx();
        let rects: HashMap<_, _> = self
            .scene
            .items
            .iter()
            .map(|i| (i.id, i.screen(self.cam, r)))
            .collect();
        let mut used = false;
        let mut hovered = None;
        for w in &mut self.scene.cables {
            let a = pins(rects[&w.from_id])[w.from_side];
            let b = pins(rects[&w.to_id])[w.to_side];
            let v = controls(a, w.from_side, b, w.to_side);
            // O fecho convexo dos controles contém a curva inteira.
            let bounds = Rect::from_points(&v).expand(8.);
            if !bounds.intersects(r) {
                continue;
            }
            let on = self.wire == Some(w.id);
            if inside && bounds.contains(p) && near(v, p) {
                hovered = Some(w.id)
            }
            if !matches!(self.drag,Some(Drag::Link(_,_,Some(k))) if k==w.id) {
                curve(g, v, if on { AQUA } else { rgb(w.color) })
            }
            if on {
                strip(c, sample(v, 0.5), |u| {
                    if palette(u, &mut w.color) {
                        self.dirty = true
                    }
                });
                for (x, id, s) in [(a, w.to_id, w.to_side), (b, w.from_id, w.from_side)] {
                    g.circle_filled(x, 7., AQUA);
                    if press && x.distance(p) < 10. {
                        self.drag = Some(Drag::Link(id, s, Some(w.id)));
                        used = true
                    }
                }
            }
        }
        if press && !used {
            if let Some(k) = hit {
                let b = rects[&k];
                let s = nearest(b, p);
                if pins(b)[s].distance(p) < 9. {
                    self.drag = Some(Drag::Link(k, s, None));
                    used = true
                }
            }
            self.wire = if hit.is_none() { hovered } else { None };
            if self.wire.is_some() {
                self.sel.clear();
                used = true
            }
        }
        if let Some(Drag::Link(k, s, old)) = self.drag {
            used = true;
            let target = hit.filter(|&h| h != k && inside);
            let (b, t) = target
                .map(|h| {
                    let b = rects[&h];
                    let t = nearest(b, p);
                    (pins(b)[t], t)
                })
                .unwrap_or((p, (s + 2) % 4));
            curve(g, controls(pins(rects[&k])[s], s, b, t), AQUA);
            if c.input(|i| i.pointer.primary_released()) {
                if let Some(h) = target {
                    if let Some(w) = self.scene.cables.iter_mut().find(|w| Some(w.id) == old) {
                        if w.from_id == k {
                            w.to_id = h;
                            w.to_side = t
                        } else {
                            w.from_id = h;
                            w.from_side = t
                        }
                    } else {
                        self.scene.cables.push(Cable {
                            id: id(),
                            from_id: k,
                            from_side: s,
                            to_id: h,
                            to_side: t,
                            color: [122; 3],
                            arrow: 0,
                            label: String::new(),
                        })
                    }
                    self.dirty = true;
                    c.request_repaint();
                }
            }
        }
        used
    }
}
