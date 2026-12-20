use super::*;
pub struct Draft {
    pub id: u64,
    pub text: String,
    pub fresh: bool,
}
pub fn rgb(v: [u8; 3]) -> Color32 {
    Color32::from_rgb(v[0], v[1], v[2])
}
fn font(i: &Item, z: f32) -> FontId {
    FontId::new(
        i.size * z,
        if i.bold {
            FontFamily::Name("bold".into())
        } else {
            FontFamily::Monospace
        },
    )
}
pub fn measure(i: &mut Item, g: &Painter) {
    if i.kind != Kind::Text {
        return;
    }
    let width = if i.fixed { i.w - 12. } else { 520. };
    let gal = g.layout(i.text.clone(), font(i, 1.), Color32::WHITE, width);
    if !i.fixed {
        i.w = (gal.size().x.ceil() + 13.).max(72.)
    }
    i.h = gal.size().y.max(i.size * 1.35) + 12.;
}
pub fn draw(i: &Item, b: Rect, g: &Painter, z: f32, selected: bool, editing: bool) {
    let col = rgb(i.color);
    let card = i.kind == Kind::Card;
    if card {
        g.rect_stroke(
            b.expand(2.),
            12.,
            (4., col.gamma_multiply(0.12)),
            StrokeKind::Middle,
        );
        g.rect(
            b,
            10.,
            BG.lerp_to_gamma(col, 0.15),
            (2., col),
            StrokeKind::Inside,
        );
    }
    if selected {
        g.rect_stroke(
            b.expand(2.),
            if card { 12. } else { 3. },
            (1., AQUA.gamma_multiply(0.65)),
            StrokeKind::Inside,
        );
    }
    if !editing {
        let color = if card { Color32::WHITE } else { col };
        let mut job = egui::text::LayoutJob::simple(
            if card {
                i.text.to_uppercase()
            } else {
                i.text.clone()
            },
            font(i, z),
            color,
            (b.width() - 10. * z).max(1.),
        );
        if card {
            job.halign = Align::Center
        }
        let gal = g.layout_job(job);
        let pos = if card {
            b.center() - vec2(0., gal.size().y / 2.)
        } else {
            b.min + Vec2::splat(6. * z)
        };
        g.with_clip_rect(b.intersect(g.clip_rect()))
            .galley(pos, gal, color);
    }
}
pub fn palette(u: &mut Ui, color: &mut [u8; 3]) -> bool {
    let old = *color;
    for v in [
        AQUA_RGB,
        [235, 84, 106],
        [245, 153, 77],
        [251, 211, 97],
        [160, 206, 105],
        [69, 188, 155],
        [99, 200, 228],
        [93, 141, 233],
        [164, 128, 245],
        [239, 153, 210],
        [240; 3],
        [142; 3],
    ] {
        let (b, res) = u.allocate_exact_size(Vec2::splat(15.), Sense::click());
        u.painter().circle_filled(b.center(), 6., rgb(v));
        if *color == v || res.hovered() {
            u.painter()
                .circle_stroke(b.center(), 7., (1., Color32::WHITE));
        }
        if res.clicked() {
            *color = v
        }
    }
    u.color_edit_button_srgb(color);
    let key = u.make_persistent_id("hex");
    let hex = format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2]);
    let mut s = if u.memory(|m| m.has_focus(key)) {
        u.data(|d| d.get_temp::<String>(key)).unwrap_or(hex)
    } else {
        hex
    };
    let field = u.add(
        TextEdit::singleline(&mut s)
            .id(key)
            .desired_width(62.)
            .char_limit(7),
    );
    if field.changed() {
        let h = s.trim_start_matches('#');
        if h.len() == 6 {
            if let Ok(n) = u32::from_str_radix(h, 16) {
                *color = [(n >> 16) as u8, (n >> 8) as u8, n as u8]
            }
        }
    }
    u.data_mut(|d| d.insert_temp(key, s));
    old != *color
}
pub fn strip(c: &Context, p: Pos2, show: impl FnOnce(&mut Ui)) {
    let s = c.screen_rect();
    let pos = pos2(
        (p.x - 220.).clamp(4., (s.right() - 460.).max(4.)),
        (p.y - 50.).clamp(42., s.bottom() - 42.),
    );
    Area::new(Id::new("palette"))
        .order(Order::Foreground)
        .fixed_pos(pos)
        .movable(false)
        .show(c, |u| {
            Frame::popup(u.style()).show(u, |u| {
                u.spacing_mut().item_spacing.x = 3.;
                u.horizontal(show);
            });
        });
}
impl Tab {
    pub fn begin(&mut self, id: u64) {
        if let Some(i) = self.scene.items.iter().find(|i| i.id == id) {
            self.wire = None;
            self.sel = HashSet::from([id]);
            self.edit = Some(Draft {
                id,
                text: i.text.clone(),
                fresh: true,
            });
        }
    }
    pub fn create(&mut self, kind: Kind, p: Pos2, text: String, edit: bool, g: &Painter) {
        let mut i = Item::new(kind, p, text, 310., 90.);
        if kind == Kind::Text {
            i.x = p.x;
            i.y = p.y;
            measure(&mut i, g)
        }
        let id = i.id;
        self.scene.items.push(Arc::new(i));
        self.scene.items.sort_by_key(|i| i.z);
        self.wire = None;
        self.sel = HashSet::from([id]);
        self.dirty = true;
        if edit {
            self.begin(id)
        }
    }
    pub fn finish(&mut self, g: &Painter, cancel: bool) {
        if let Some(e) = self.edit.take() {
            if let Some(i) = self.scene.items.iter_mut().find(|i| i.id == e.id) {
                if !cancel && i.text != e.text && (i.kind != Kind::Image || !e.text.is_empty()) {
                    let i = Arc::make_mut(i);
                    i.text = e.text;
                    measure(i, g);
                    self.dirty = true;
                }
                if i.kind == Kind::Text && i.text.is_empty() {
                    self.scene.items.retain(|i| i.id != e.id);
                    self.sel.remove(&e.id);
                    self.dirty = true;
                }
            }
        }
    }
    pub fn editor(&mut self, u: &mut Ui, r: Rect) {
        let Some(e) = &mut self.edit else { return };
        if e.fresh {
            e.fresh = false;
            u.ctx().request_repaint();
            return;
        }
        let Some(i) = self.scene.items.iter().find(|i| i.id == e.id) else {
            return;
        };
        let z = self.cam.zoom;
        let b = i.screen(self.cam, r);
        let single = i.kind == Kind::Image;
        let area = if single {
            Rect::from_min_size(b.min - vec2(0., 22.), vec2(b.width().max(130.), 21.))
        } else if i.kind == Kind::Card {
            b.shrink(4.)
        } else {
            Rect::from_min_size(
                b.min,
                vec2(
                    if i.fixed { b.width() } else { 532. * z },
                    b.height().max(34.),
                ),
            )
        };
        let field = if single {
            TextEdit::singleline(&mut e.text).font(FontId::monospace(12.))
        } else {
            TextEdit::multiline(&mut e.text)
                .font(font(i, z))
                .desired_rows(1)
        };
        let res = u.put(
            area,
            field
                .id(Id::new(("edit", e.id)))
                .desired_width(area.width())
                .text_color(if i.kind == Kind::Text {
                    rgb(i.color)
                } else {
                    Color32::WHITE
                }),
        );
        let esc = u.input(|i| i.key_pressed(Key::Escape));
        if esc || res.clicked_elsewhere() || single && u.input(|i| i.key_pressed(Key::Enter)) {
            self.finish(u.painter(), esc && single);
            u.ctx().request_repaint()
        } else {
            res.request_focus()
        }
    }
}
