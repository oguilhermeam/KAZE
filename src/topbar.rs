use super::*;

impl App {
    pub fn topbar(&mut self, c: &Context, action: &mut Option<usize>) {
        TopBottomPanel::top("tabs")
            .exact_height(46.)
            .frame(Frame::new().fill(BG))
            .show(c, |u| {
                let r = u.max_rect();
                let y = r.center().y;
                let g = u.painter().clone();
                g.hline(r.x_range(), r.bottom() - 0.5, (1., Color32::from_gray(53)));
                // O símbolo e o nome compartilham o eixo vertical da barra.
                // Em janelas estreitas, reserve o espaço para as abas.
                let wide = r.width() >= 640.;
                let offset = if wide { 56. } else { 0. };
                let dpi = c.pixels_per_point();
                let width = if dpi > 1.05 { 48 } else { 24 };
                let origin = pos2(
                    ((r.left() + 12.) * dpi).round() / dpi,
                    ((y - 10.) * dpi).round() / dpi,
                );
                let b = Rect::from_min_size(origin, vec2(24., 20.));
                if let Some(tex) =
                    c.data(|d| d.get_temp::<TextureHandle>(Id::new(("kaze_logo", width))))
                {
                    g.image(
                        tex.id(),
                        b,
                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                        Color32::WHITE,
                    );
                }
                if wide {
                    g.text(
                        pos2(b.right() + 7., y),
                        Align2::LEFT_CENTER,
                        "KAZE",
                        FontId::new(15., FontFamily::Name("bold".into())),
                        Color32::from_rgb(213, 244, 236),
                    );
                    g.vline(
                        r.left() + 96.,
                        y - 9.0..=y + 9.,
                        (1., Color32::from_gray(64)),
                    );
                }
                u.interact(
                    Rect::from_min_max(b.min, b.max + vec2(if wide { 46. } else { 0. }, 0.)),
                    Id::new("brand"),
                    Sense::hover(),
                )
                .on_hover_text("KAZE by Kazenji Company\nLet your ideas flow like the wind.");
                let menu = Rect::from_center_size(pos2(r.left() + offset + 88., y), vec2(80., 28.));
                u.scope_builder(
                    UiBuilder::new()
                        .max_rect(menu)
                        .layout(Layout::left_to_right(Align::Center)),
                    |u| {
                        u.visuals_mut().widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                        u.spacing_mut().button_padding = vec2(8., 5.);
                        let res = u.menu_button(
                            RichText::new(tr("File  ", "Arquivo  ")).color(Color32::from_gray(220)),
                            |u| {
                                u.set_min_width(175.);
                                for (i, title) in [
                                    tr("New Board", "Novo"),
                                    tr("Open…", "Abrir…"),
                                    tr("Save", "Salvar"),
                                    tr("Save As…", "Salvar como…"),
                                    tr("Close Tab", "Fechar"),
                                    tr(
                                        "Open .kaze files with KAZE",
                                        "Associar arquivos .kaze a este app",
                                    ),
                                ]
                                .iter()
                                .enumerate()
                                {
                                    if i == 5 {
                                        u.separator();
                                    }
                                    if u.button(*title).clicked() {
                                        *action = Some(i);
                                        u.close_menu()
                                    }
                                }
                                self.updates.menu(u);
                            },
                        );
                        let a = res.response.rect.right_center() - vec2(12., 0.);
                        g.add(Shape::line(
                            vec![a + vec2(-3., -1.5), a + vec2(0., 1.5), a + vec2(3., -1.5)],
                            (1.2, Color32::from_gray(172)),
                        ));
                    },
                );
                g.vline(
                    r.left() + offset + 135.,
                    y - 9.0..=y + 9.,
                    (1., Color32::from_gray(64)),
                );
                let left = r.left() + offset + 152.;
                let end = r.right() - 132.;
                let width = (end - left - 80.)
                    .min(156. * self.tabs.len() as f32)
                    .max(68.);
                let tabs = Rect::from_min_size(pos2(left, y - 16.), vec2(width, 32.));
                let mut swap = None;
                u.scope_builder(
                    UiBuilder::new()
                        .max_rect(tabs)
                        .layout(Layout::left_to_right(Align::Center)),
                    |u| {
                        ScrollArea::horizontal()
                            .scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
                            .show(u, |u| {
                                u.spacing_mut().item_spacing.x = 6.;
                                for (i, t) in self.tabs.iter().enumerate() {
                                    let name = t
                                        .path
                                        .as_deref()
                                        .and_then(|p| p.file_name())
                                        .and_then(|s| s.to_str())
                                        .unwrap_or(tr("Untitled", "Sem título"));
                                    let (b, _) =
                                        u.allocate_exact_size(vec2(150., 30.), Sense::hover());
                                    let mut body = b;
                                    body.max.x -= 28.;
                                    let select = u.interact(
                                        body,
                                        Id::new(("tab", i)),
                                        Sense::click_and_drag(),
                                    );
                                    if select.clicked() || select.drag_started() {
                                        self.a = i
                                    }
                                    if select.drag_started() {
                                        self.drag_tab = Some(i)
                                    }
                                    if select.contains_pointer() && self.drag_tab.is_some() {
                                        swap = Some(i)
                                    }
                                    if i == self.a
                                        && !u.input(|i| i.pointer.primary_down())
                                        && u.ctx()
                                            .data(|d| d.get_temp::<usize>(Id::new("visible_tab")))
                                            != Some(i)
                                    {
                                        select.scroll_to_me(None);
                                        u.ctx()
                                            .data_mut(|d| d.insert_temp(Id::new("visible_tab"), i));
                                    }
                                    let active = i == self.a;
                                    let paint = u.painter();
                                    paint.rect_filled(
                                        b,
                                        7.,
                                        if active {
                                            TINT
                                        } else {
                                            Color32::from_gray(if select.hovered() {
                                                42
                                            } else {
                                                35
                                            })
                                        },
                                    );
                                    let mut pos = b.left_center() + vec2(12., 0.);
                                    if t.dirty {
                                        paint.circle_filled(pos, 3.5, AQUA);
                                        pos.x += 11.;
                                    }
                                    let color = if active {
                                        AQUA
                                    } else {
                                        Color32::from_gray(177)
                                    };
                                    let mut job = egui::text::LayoutJob::simple(
                                        name.into(),
                                        FontId::monospace(13.),
                                        color,
                                        body.right() - pos.x - 3.,
                                    );
                                    job.wrap.max_rows = 1;
                                    job.wrap.break_anywhere = true;
                                    let gal = paint.layout_job(job);
                                    paint.galley(pos - vec2(0., gal.size().y / 2.), gal, color);
                                    let center = b.right_center() - vec2(16., 0.);
                                    let x = u.interact(
                                        Rect::from_center_size(center, Vec2::splat(20.)),
                                        Id::new(("close", i)),
                                        Sense::click(),
                                    );
                                    if x.hovered() {
                                        paint.rect_filled(x.rect, 4., Color32::from_gray(73));
                                    }
                                    for dy in [-3.5, 3.5] {
                                        paint.line_segment(
                                            [center - vec2(3.5, dy), center + vec2(3.5, dy)],
                                            (1.25, Color32::from_gray(188)),
                                        );
                                    }
                                    if x.clicked() {
                                        self.a = i;
                                        *action = Some(4)
                                    }
                                }
                            });
                    },
                );
                if let (Some(x), Some(y)) = (self.drag_tab, swap) {
                    self.tabs.swap(x, y);
                    self.a = y;
                    self.drag_tab = Some(y)
                }
                if !c.input(|i| i.pointer.primary_down()) {
                    self.drag_tab = None
                }
                let plus = tabs.right_center() + vec2(16., 0.);
                let add = u
                    .interact(
                        Rect::from_center_size(plus, Vec2::splat(26.)),
                        Id::new("new_tab"),
                        Sense::click(),
                    )
                    .on_hover_text(tr("New tab · Ctrl+T", "Nova aba · Ctrl+T"));
                if add.hovered() {
                    g.rect_filled(add.rect, 6., TINT);
                }
                for d in [Vec2::X, Vec2::Y] {
                    g.line_segment(
                        [plus - d * 6., plus + d * 6.],
                        (
                            1.5,
                            if add.hovered() {
                                AQUA
                            } else {
                                Color32::from_gray(195)
                            },
                        ),
                    );
                }
                if add.clicked() {
                    *action = Some(0)
                }
                window::caption(
                    u,
                    Rect::from_min_max(
                        pos2(plus.x + 16., r.top() + 5.),
                        pos2(end, r.bottom() - 5.),
                    ),
                );
            });
    }
}
