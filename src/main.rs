#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use egui::*;
mod io_kaze;
mod topbar;
mod update;
mod window;
use io_kaze::*;
mod history;
use history::*;
mod cable;
use cable::*;
mod edit;
use edit::*;
mod board;
mod media;
use board::Scene;
use board::*;
use media::*;
#[link(name = "user32")]
extern "system" {
    fn GetKeyState(key: i32) -> i16;
}
fn is_kaze(p: &std::path::Path) -> bool {
    p.extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("kaze"))
}
fn is_board(p: &std::path::Path) -> bool {
    is_kaze(p) || p.extension().is_some_and(|x| x.eq_ignore_ascii_case("obo"))
}
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
#[cfg(test)]
mod tests;
const BG: Color32 = Color32::from_gray(30);
// Mesmo verde-água do segundo traço do K no SVG.
const AQUA_RGB: [u8; 3] = [105, 237, 206];
const AQUA: Color32 = Color32::from_rgb(AQUA_RGB[0], AQUA_RGB[1], AQUA_RGB[2]);
const TINT: Color32 = Color32::from_rgb(37, 61, 57);
const PRESSED: Color32 = Color32::from_rgb(25, 94, 82);
static PT_BR: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
fn portuguese() -> bool {
    PT_BR.get().copied().unwrap_or(false)
}
fn tr(en: &'static str, pt: &'static str) -> &'static str {
    if portuguese() {
        pt
    } else {
        en
    }
}
fn main() -> eframe::Result {
    let lang = std::env::current_exe()
        .ok()
        .and_then(|p| std::fs::read_to_string(p.with_file_name("kaze.installed")).ok());
    let _ = PT_BR.set(lang.as_deref().is_some_and(|s| s.trim() == "pt-BR"));
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/kaze-64.png")).unwrap();

    eframe::run_native(
        "KAZE",
        eframe::NativeOptions {
            renderer: eframe::Renderer::Glow,
            viewport: ViewportBuilder::default()
                .with_icon(icon)
                .with_decorations(false)
                .with_inner_size([1152., 740.])
                .with_min_inner_size([470., 350.]),
            ..Default::default()
        },
        Box::new(move |cc| {
            window::install(cc);
            let c = &cc.egui_ctx;
            setup(c);
            for (width, data) in [
                (24, include_bytes!("../assets/mark-24.png").as_slice()),
                (48, include_bytes!("../assets/mark-48.png").as_slice()),
            ] {
                let glyph = eframe::icon_data::from_png_bytes(data).unwrap();
                let logo = ColorImage::from_rgba_unmultiplied(
                    [glyph.width as usize, glyph.height as usize],
                    &glyph.rgba,
                );
                let mark = c.load_texture("KAZE", logo, TextureOptions::LINEAR);
                c.data_mut(|d| d.insert_temp(Id::new(("kaze_logo", width)), mark));
            }
            Ok(Box::new(App::new(c)))
        }),
    )
}
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
struct Camera {
    x: f32,
    y: f32,
    zoom: f32,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            x: 0.,
            y: 0.,
            zoom: 1.,
        }
    }
}
impl Camera {
    fn screen(self, r: Rect, p: Pos2) -> Pos2 {
        r.center() + (p - pos2(self.x, self.y)) * self.zoom
    }
    fn world(self, r: Rect, p: Pos2) -> Pos2 {
        pos2(self.x, self.y) + (p - r.center()) / self.zoom
    }
    fn scale(&mut self, r: Rect, p: Pos2, k: f32) {
        let a = self.world(r, p);
        self.zoom = (self.zoom * k).clamp(0.1, 4.);
        let d = a - self.world(r, p);
        self.x += d.x;
        self.y += d.y;
    }
}
#[derive(Default)]
struct Tab {
    backup: Option<PathBuf>,
    lock: Option<std::fs::File>,
    recovered: Option<u64>,
    hist: History,
    wire: Option<u64>,
    edit: Option<Draft>,
    menu: Option<Pos2>,
    uid: Uid,
    scene: Scene,
    sel: HashSet<u64>,
    drag: Option<Drag>,
    cam: Camera,
    path: Option<PathBuf>,
    dirty: bool,
    pan: bool,
}
impl Tab {
    fn remove_selected(&mut self) {
        if self.wire.is_none() && self.sel.is_empty() {
            return;
        }
        self.scene.items.retain(|i| !self.sel.contains(&i.id));
        self.scene.cables.retain(|w| {
            Some(w.id) != self.wire
                && !self.sel.contains(&w.from_id)
                && !self.sel.contains(&w.to_id)
        });
        self.sel.clear();
        self.wire = None;
        self.dirty = true;
    }
    fn reset(&mut self, _r: Rect) {
        self.cam = Camera::default();
        let b = self
            .scene
            .items
            .iter()
            .fold(Rect::NOTHING, |b, i| b.union(i.rect()));
        if b.is_positive() {
            self.cam.x = b.center().x;
            self.cam.y = b.center().y;
            self.cam.zoom = ((_r.size() - vec2(150., 100.)) / b.size())
                .min_elem()
                .clamp(0.1, 1.);
        }
    }
    fn canvas(&mut self, u: &mut Ui, r: Rect, over: bool, media: &mut Media, clip: &mut Scene) {
        let c = u.ctx().clone();
        let (p, m, d, scroll, zoom, mid, left, space, press) = c.input(|i| {
            (
                i.pointer.hover_pos().unwrap_or(r.center()),
                i.modifiers,
                i.pointer.delta(),
                i.raw_scroll_delta,
                i.zoom_delta(),
                i.pointer.middle_down(),
                i.pointer.primary_down(),
                i.key_down(Key::Space),
                i.pointer.any_pressed(),
            )
        });
        let inside = r.contains(p) && !over && u.rect_contains_pointer(r);
        if inside {
            if m.ctrl {
                self.cam.scale(r, p, zoom)
            } else {
                let s = if m.shift {
                    vec2(scroll.x + scroll.y, 0.)
                } else {
                    scroll
                };
                self.cam.x -= s.x / self.cam.zoom;
                self.cam.y -= s.y / self.cam.zoom;
            }
        }
        if press && inside && (mid || left && space) {
            self.pan = true
        }
        if !mid && !left {
            self.pan = false
        }
        if self.pan && !press {
            self.cam.x -= d.x / self.cam.zoom;
            self.cam.y -= d.y / self.cam.zoom;
            c.set_cursor_icon(CursorIcon::Grabbing)
        }
        let cam = self.cam;
        let z = cam.zoom;
        let g = u.painter_at(r);
        if z >= 0.4 {
            let step = z * 24.;
            let origin = cam.screen(r, Pos2::ZERO) - r.min;
            // Uma malha por quadro, sem alocar uma Shape para cada ponto.
            let mut dots = Mesh::default();
            let count = ((r.width() / step).ceil() as usize + 1)
                * ((r.height() / step).ceil() as usize + 1);
            dots.reserve_vertices(count * 4);
            dots.reserve_triangles(count * 2);
            let mut y = r.top() + origin.y.rem_euclid(step);
            while y < r.bottom() {
                let mut x = r.left() + origin.x.rem_euclid(step);
                while x < r.right() {
                    dots.add_colored_rect(
                        Rect::from_center_size(pos2(x, y), Vec2::splat(2.)),
                        Color32::from_gray(46),
                    );
                    x += step;
                }
                y += step;
            }
            g.add(dots);
        }
        let q = cam.world(r, if r.contains(p) { p } else { r.center() });
        let mut paths = c.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .filter(|p| !is_board(p))
                .collect::<Vec<_>>()
        });
        let v = unsafe { GetKeyState(86) } < 0 && m.ctrl;
        let paste = c.input(|i| {
            i.events.iter().find_map(|e| {
                if let Event::Paste(s) = e {
                    Some(s.clone())
                } else {
                    None
                }
            })
        });
        let editing = self.edit.is_some() || c.wants_keyboard_input();
        if !editing {
            self.shortcuts(&c, clip)
        }
        let release = c.input(|i| i.key_released(Key::V));
        let hit_v = !editing && (paste.is_some() || (!media.held && (v || release && m.ctrl)));
        media.held = !release && (v || paste.is_some() || media.held && m.ctrl);
        if hit_v {
            if let Some(s) = paste {
                let list: Vec<_> = s
                    .lines()
                    .map(|x| PathBuf::from(x.trim().trim_matches('"')))
                    .collect();
                if s == format!("KAZE:{}", std::process::id()) {
                    self.insert(clip, Some(q))
                } else if !list.is_empty() && list.iter().all(|x| x.is_file()) {
                    paths.extend(list)
                } else {
                    self.create(Kind::Text, q, s, false, &g)
                }
            } else {
                let _ = media.tx.send(Job::Import(self.uid.get(), q, vec![]));
            }
        }
        if !paths.is_empty() {
            let _ = media.tx.send(Job::Import(self.uid.get(), q, paths));
        }
        let hit = self
            .scene
            .items
            .iter()
            .rev()
            .find(|i| {
                let mut b = i.screen(cam, r);
                if i.kind == Kind::Image {
                    b.min.y -= 20.
                }
                b.expand(8.).contains(p)
            })
            .map(|i| i.id);
        let wire_used = self.wires(
            &g,
            r,
            p,
            hit,
            !editing && press && inside && left && !space && self.menu.is_none(),
            inside,
        );
        let mut blocked = editing || wire_used;
        if !editing && c.input(|i| i.key_pressed(Key::Delete)) {
            self.remove_selected()
        }

        if !editing {
            if self.sel.len() == 1 {
                if let Some(i) = self
                    .scene
                    .items
                    .iter_mut()
                    .find(|i| self.sel.contains(&i.id) && i.kind != Kind::Image)
                {
                    let mut tmp = (i.color, i.size, i.bold);
                    strip(&c, i.screen(cam, r).center_top(), |u| {
                        palette(u, &mut tmp.0);
                        if u.small_button("−").clicked() {
                            tmp.1 = (tmp.1 - 2.).max(8.)
                        }
                        u.label(format!("{}", tmp.1));
                        if u.small_button("+").clicked() {
                            tmp.1 = (tmp.1 + 2.).min(144.)
                        }
                        if i.kind == Kind::Text && u.selectable_label(tmp.2, "B").clicked() {
                            tmp.2 = !tmp.2
                        }
                    });
                    if tmp != (i.color, i.size, i.bold) {
                        let i = Arc::make_mut(i);
                        (i.color, i.size, i.bold) = tmp;
                        measure(i, &g);
                        self.dirty = true
                    }
                }
            }
            if inside && c.input(|i| i.pointer.secondary_clicked()) {
                self.menu = Some(p);
                if let Some(k) = hit {
                    self.sel = HashSet::from([k]);
                } else {
                    self.sel.clear()
                }
            }
            if let Some(pos) = self.menu {
                blocked = true;
                let mut cmd = None;
                let menu = Area::new(Id::new("context"))
                    .order(Order::Foreground)
                    .fixed_pos(pos)
                    .movable(false)
                    .show(&c, |u| {
                        Frame::popup(u.style()).show(u, |u| {
                            if u.button(tr("New Title Card", "Novo card de título"))
                                .clicked()
                            {
                                cmd = Some(0)
                            }
                            if !self.sel.is_empty() {
                                if u.button(tr("Bring to Front", "Trazer para frente"))
                                    .clicked()
                                {
                                    cmd = Some(1)
                                }
                                if u.button(tr("Send to Back", "Enviar para trás")).clicked() {
                                    cmd = Some(2)
                                }
                            }
                        });
                    });
                if cmd.is_some()
                    || menu.response.clicked_elsewhere()
                    || c.input(|i| i.key_pressed(Key::Escape))
                {
                    self.menu = None
                }
                match cmd {
                    Some(0) => self.create(
                        Kind::Card,
                        cam.world(r, pos),
                        tr("Title", "Título").into(),
                        true,
                        &g,
                    ),
                    Some(n) => {
                        let z = if n == 1 {
                            self.scene.items.last().unwrap().z + 1
                        } else {
                            self.scene.items.first().unwrap().z - 1
                        };
                        for i in &mut self.scene.items {
                            if self.sel.contains(&i.id) {
                                Arc::make_mut(i).z = z
                            }
                        }
                        self.scene.items.sort_by_key(|i| i.z);
                        self.dirty = true
                    }
                    _ => {}
                }
            }
            if inside && !blocked && !m.ctrl && !c.wants_keyboard_input() {
                let dbl = c.input(|i| i.pointer.button_double_clicked(PointerButton::Primary));
                if dbl {
                    if let Some(k) = hit {
                        let i = self.scene.items.iter().find(|i| i.id == k).unwrap();
                        if i.kind != Kind::Image || p.y < i.screen(cam, r).top() {
                            self.begin(k)
                        }
                    } else {
                        self.create(Kind::Text, q, String::new(), true, &g)
                    }
                } else if c.input(|i| i.key_pressed(Key::T)) {
                    self.create(Kind::Text, q, String::new(), true, &g)
                } else if c.input(|i| i.key_pressed(Key::C)) {
                    self.create(Kind::Card, q, tr("Title", "Título").into(), true, &g)
                }
            }
            if c.input(|i| i.key_pressed(Key::Escape)) {
                self.wire = None;
                self.sel.clear();
                self.drag = None
            }
        }
        if press && inside && left && !space && !blocked {
            if let Some(k) = hit {
                let i = self.scene.items.iter().find(|i| i.id == k).unwrap();
                let corner = if i.kind == Kind::Text && (i.screen(cam, r).right() - p.x).abs() < 6.
                {
                    Some(2)
                } else {
                    corners(i.screen(cam, r))
                        .iter()
                        .position(|x| x.distance(p) < 8.)
                };
                if m.ctrl && !self.sel.insert(k) {
                    self.sel.remove(&k);
                } else {
                    if !self.sel.contains(&k) {
                        self.sel.clear();
                        self.sel.insert(k);
                    }
                    self.drag = Some(if let Some(j) = corner {
                        Drag::Resize(k, j, i.rect())
                    } else {
                        Drag::Move
                    });
                }
            } else if m.shift {
                self.drag = Some(Drag::Box(p))
            } else {
                self.sel.clear();
                self.pan = true
            }
        }
        if !left {
            self.drag = None
        }
        if let Some(drag) = &self.drag {
            match *drag {
                Drag::Move if !press && d != Vec2::ZERO => {
                    for i in &mut self.scene.items {
                        if self.sel.contains(&i.id) {
                            let i = Arc::make_mut(i);
                            i.x += d.x / z;
                            i.y += d.y / z;
                            self.dirty = true;
                        }
                    }
                }
                Drag::Resize(k, j, b) if !press => {
                    if let Some(i) = self.scene.items.iter_mut().find(|i| i.id == k) {
                        let i = Arc::make_mut(i);
                        let a = corners(b)[(j + 2) % 4];
                        let diff = corners(b)[j] - a;
                        let sign = vec2(diff.x.signum(), diff.y.signum());
                        let mut size = ((q - a) * sign).max(vec2(60., 24.));
                        if !m.shift && i.kind == Kind::Image {
                            size.y = size.x * b.height() / b.width()
                        }
                        let min = a.min(a + size * sign);
                        i.x = min.x;
                        i.y = min.y;
                        i.w = size.x;
                        i.h = size.y;
                        if i.kind == Kind::Text {
                            i.fixed = true;
                            i.y = b.top();
                            measure(i, &g)
                        }
                        self.dirty = true;
                    }
                }
                Drag::Box(a) => {
                    let b = Rect::from_two_pos(a, p);
                    g.rect(
                        b,
                        1.,
                        AQUA.gamma_multiply(0.15),
                        (1., AQUA),
                        StrokeKind::Inside,
                    );
                    self.sel = self
                        .scene
                        .items
                        .iter()
                        .filter(|i| i.screen(cam, r).intersects(b))
                        .map(|i| i.id)
                        .collect();
                }
                _ => {}
            }
        }
        for i in &self.scene.items {
            let b = i.screen(cam, r);
            // Culling antes de pedir pixels ao worker ou compor texto.
            if !r.intersects(b.expand(22.)) {
                continue;
            }
            let selected = self.sel.contains(&i.id);
            let border = if selected {
                Stroke::new(2_f32, AQUA)
            } else {
                Stroke::new(1_f32, Color32::from_gray(58))
            };
            if i.kind == Kind::Image {
                if let Some(tex) = media.texture(i, b.size().max_elem() < 280.) {
                    Image::new((tex, b.size())).corner_radius(12).paint_at(u, b);
                }
                g.rect_stroke(b, 12., border, StrokeKind::Inside);
                let mut job = egui::text::LayoutJob::simple(
                    i.text.clone(),
                    FontId::monospace(12.),
                    Color32::from_gray(154),
                    b.width(),
                );
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                g.galley(b.min - vec2(0., 19.), g.layout_job(job), Color32::GRAY);
            } else {
                draw(
                    i,
                    b,
                    &g,
                    z,
                    selected,
                    self.edit.as_ref().is_some_and(|e| e.id == i.id),
                )
            }
            if selected && i.kind != Kind::Text {
                for x in corners(b) {
                    g.rect_filled(
                        Rect::from_center_size(x, Vec2::splat(7.)),
                        2.,
                        Color32::WHITE,
                    );
                }
            }
        }
        for i in &self.scene.items {
            if self.sel.contains(&i.id) || hit == Some(i.id) {
                let b = i.screen(cam, r);
                if r.intersects(b) {
                    for x in pins(b) {
                        g.circle(
                            x,
                            4.,
                            if self.sel.contains(&i.id) {
                                AQUA
                            } else {
                                Color32::from_gray(195)
                            },
                            (1., BG),
                        );
                    }
                }
            }
        }
        self.editor(u, r);
    }
}
struct App {
    updates: update::Updates,
    timer: Instant,
    clip: Scene,
    media: Media,
    tabs: Vec<Tab>,
    a: usize,
    drag_tab: Option<usize>,
}
impl App {
    fn new(_c: &Context) -> Self {
        let mut tabs = recover();
        if let Some(path) = std::env::args_os().nth(1) {
            match open(&PathBuf::from(path)) {
                Ok(t) => tabs.push(t),
                Err(e) => notify(e),
            }
        }
        if tabs.is_empty() {
            tabs.push(Tab::default())
        }
        Self {
            updates: update::Updates::init(_c),
            timer: Instant::now(),
            clip: Scene::default(),
            media: Media::new(_c.clone()),
            a: tabs.len() - 1,
            tabs,
            drag_tab: None,
        }
    }
    fn load(&mut self, p: PathBuf) {
        match open(&p) {
            Ok(t) => {
                self.tabs.push(t);
                self.a = self.tabs.len() - 1
            }
            Err(e) => notify(e),
        }
    }
    fn action(&mut self, n: usize) {
        match n {
            0 => {
                self.tabs.push(Tab::default());
                self.a = self.tabs.len() - 1;
            }
            1 => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("KAZE", &["kaze", "obo"])
                    .pick_file()
                {
                    self.load(path)
                }
            }
            2 | 3 => {
                self.tabs[self.a].store(n == 3);
            }
            5 => match associate() {
                Ok(()) => notify(tr(
                    "KAZE is now registered to open .kaze files for this user.",
                    "Associação registrada para este usuário.",
                )),
                Err(e) => notify(e),
            },
            4 => {
                let a = self.a;
                if !self.tabs[a].confirm() {
                    return;
                }
                self.tabs[a].cleanup();
                self.tabs.remove(a);
                if self.tabs.is_empty() {
                    self.tabs.push(Tab::default())
                }
                self.a = a.min(self.tabs.len() - 1);
            }
            _ => {}
        }
    }
}
impl eframe::App for App {
    fn raw_input_hook(&mut self, _: &Context, input: &mut RawInput) {
        // O atlas cresce em altura conforme entram glifos. Um limite estável
        // evita alocar uma linha com a largura máxima da GPU (até 16K).
        input.max_texture_side = Some(input.max_texture_side.unwrap_or(2048).min(2048));
    }
    fn update(&mut self, c: &Context, frame: &mut eframe::Frame) {
        window::corners(c, frame);
        // Depois da inicialização do OpenGL, dispense uma única vez as
        // páginas frias de partida. Os próximos quadros tornam residentes
        // as páginas usadas para desenhar. Nunca repetir em idle ou no pan.
        let pass = c.cumulative_pass_nr();
        if pass <= 3 && self.tabs.len() == 1 && self.tabs[0].scene.items.is_empty() {
            if pass == 2 {
                release_startup_pages();
            }
            c.request_repaint();
        }
        self.render(c);
        window::resize(c);
    }
}
impl App {
    fn render(&mut self, c: &Context) {
        let start = Instant::now();
        while let Ok(rep) = self.media.rx.try_recv() {
            match rep {
                Reply::Batch(uid, list) => {
                    if let Some(t) = self.tabs.iter_mut().find(|t| t.uid.0 == Some(uid)) {
                        t.sel = list.iter().map(|i| i.id).collect();
                        t.scene.items.extend(list.into_iter().map(Arc::new));
                        t.scene.items.sort_by_key(|i| i.z);
                        t.dirty = true;
                        t.wire = None;
                        if t.drag.is_none() && t.edit.is_none() {
                            t.commit()
                        }
                    }
                }
                Reply::Pixels(k, b, s) => self.media.upload(c, k, b, s),
                Reply::Error(e) => {
                    rfd::MessageDialog::new()
                        .set_title("KAZE")
                        .set_description(e)
                        .show();
                }
            }
        }
        let painter = c.debug_painter();
        let finish = |t: &mut Tab| {
            t.finish(&painter, false);
            t.drag = None;
            t.commit();
        };
        if !c.input(|i| i.viewport().close_requested()) {
            self.updates.poll(c);
        }
        if c.input(|i| i.viewport().close_requested()) {
            for t in &mut self.tabs {
                finish(t);
                if self.updates.pending.is_some() && t.dirty {
                    if !update::ask_save() || !t.store(false) {
                        self.updates.pending = None;
                        c.send_viewport_cmd(ViewportCommand::CancelClose);
                        return;
                    }
                } else if !t.confirm() {
                    c.send_viewport_cmd(ViewportCommand::CancelClose);
                    return;
                }
            }
            if let Some(package) = self.updates.pending.take() {
                if let Err(e) = package.apply() {
                    notify(e);
                    c.send_viewport_cmd(ViewportCommand::CancelClose);
                    return;
                }
            }
            for t in &mut self.tabs {
                t.cleanup()
            }
            return;
        }
        for f in c.input(|i| i.raw.dropped_files.clone()) {
            if let Some(p) = f.path.filter(|p| is_board(p)) {
                self.load(p)
            }
        }
        if self.timer.elapsed() >= Duration::from_secs(60) {
            for t in &mut self.tabs {
                if let Err(e) = t.autosave() {
                    notify(e)
                }
            }
            self.timer = Instant::now()
        }
        let old = self.a;
        let mut action = None;
        let mut tool = None;
        let (m, keys) = c.input(|i| {
            (
                i.modifiers,
                i.events
                    .iter()
                    .filter_map(|e| {
                        if let Event::Key {
                            key,
                            pressed: true,
                            repeat: false,
                            ..
                        } = e
                        {
                            Some(*key)
                        } else {
                            None
                        }
                    })
                    .collect::<Vec<_>>(),
            )
        });
        let key = |k| keys.contains(&k);
        if m.ctrl {
            if key(Key::Tab) {
                self.a = (self.a + if m.shift { self.tabs.len() - 1 } else { 1 }) % self.tabs.len()
            }
            for (k, n) in [
                (Key::T, 0),
                (Key::O, 1),
                (Key::S, if m.shift { 3 } else { 2 }),
                (Key::W, 4),
            ] {
                if key(k) {
                    action = Some(n)
                }
            }
            if key(Key::Num0) {
                tool = Some(1)
            }
            if self.tabs[self.a].edit.is_none() && key(Key::Z) {
                tool = Some(if m.shift { 5 } else { 4 })
            }
            if key(Key::Y) {
                tool = Some(5)
            }
        }
        if key(Key::F11) {
            tool = Some(3)
        }
        self.topbar(c, &mut action);
        if old != self.a && self.drag_tab.is_none() {
            finish(&mut self.tabs[old])
        }
        if let Some(n) = action {
            finish(&mut self.tabs[self.a]);
            self.action(n)
        }
        if self.drag_tab.is_some() && action.is_some() {
            self.drag_tab = None
        }
        CentralPanel::default()
            .frame(Frame::new().fill(BG))
            .show(c, |u| {
                let r = u.max_rect();
                let t = &mut self.tabs[self.a];
                let bar =
                    Rect::from_center_size(pos2(r.right() - 36., r.center().y), vec2(42., 224.));
                let layer = LayerId::new(Order::Middle, Id::new("tools"));
                let g = c.layer_painter(layer);
                g.rect_filled(bar, 10., Color32::from_gray(37));
                for (i, label) in [
                    tr("Zoom in · Ctrl+Scroll", "Ampliar · Ctrl+roda"),
                    tr("Fit to content · Ctrl+0", "Centralizar · Ctrl+0"),
                    tr("Zoom out · Ctrl+Scroll", "Reduzir · Ctrl+roda"),
                    tr("Toggle full screen · F11", "Tela cheia · F11"),
                    tr("Undo · Ctrl+Z", "Desfazer · Ctrl+Z"),
                    tr("Redo · Ctrl+Y", "Refazer · Ctrl+Y"),
                ]
                .iter()
                .enumerate()
                {
                    let p = bar.center_top()
                        + vec2(0., 22. + 34. * i as f32 + if i >= 4 { 10. } else { 0. });
                    let b = Rect::from_center_size(p, Vec2::splat(32.));
                    let on = i < 4 || t.hist.can(i == 5);
                    let res = u
                        .interact(b, Id::new(("tool", i)), Sense::click())
                        .on_hover_text(*label);
                    if res.hovered() && on {
                        g.rect_filled(b, 6., TINT);
                    }
                    if res.clicked() && on {
                        tool = Some(i)
                    }
                    let s = Stroke::new(
                        1.6_f32,
                        if on && res.hovered() {
                            AQUA
                        } else {
                            Color32::from_gray(if on { 218 } else { 85 })
                        },
                    );
                    let line = |v: &[(f32, f32)]| {
                        g.add(Shape::line(
                            v.iter().map(|&(x, y)| p + vec2(x, y)).collect(),
                            s,
                        ))
                    };
                    match i {
                        0 | 2 => {
                            line(&[(-7., 0.), (7., 0.)]);
                            if i == 0 {
                                line(&[(0., -7.), (0., 7.)]);
                            }
                        }
                        1 => {
                            g.add(Shape::line(
                                (0..28)
                                    .map(|j| p + Vec2::angled(j as f32 * 0.2) * 7.)
                                    .collect(),
                                s,
                            ));
                            line(&[(0., -6.), (6., -5.), (5., -11.)]);
                        }
                        3 => {
                            for x in [-8., 8.] {
                                for y in [-8., 8.] {
                                    line(&[(x * 0.4, y), (x, y), (x, y * 0.4)]);
                                }
                            }
                            g.hline(
                                bar.x_range().shrink(7.),
                                p.y + 22.,
                                (1., Color32::from_gray(58)),
                            );
                        }
                        _ => {
                            let x = if i == 4 { 1. } else { -1. };
                            line(&[(7. * x, 6.), (7. * x, 1.), (4. * x, -3.), (-7. * x, -3.)]);
                            line(&[(-2. * x, -8.), (-7. * x, -3.), (-2. * x, 2.)]);
                        }
                    }
                }
                match tool {
                    Some(n @ (4 | 5)) if t.edit.is_none() => t.travel(n == 5),
                    Some(0) => t.cam.scale(r, r.center(), 1.15),
                    Some(2) => t.cam.scale(r, r.center(), 0.85),
                    Some(1) => t.reset(r),
                    Some(3) => c.send_viewport_cmd(ViewportCommand::Fullscreen(
                        !c.input(|i| i.viewport().fullscreen.unwrap_or(false)),
                    )),
                    _ => {}
                }
                t.canvas(
                    u,
                    r,
                    u.rect_contains_pointer(bar),
                    &mut self.media,
                    &mut self.clip,
                );
                if t.drag.is_none() && t.edit.is_none() && !c.input(|i| i.pointer.primary_down()) {
                    t.commit()
                } else if t.edit.is_some() {
                    t.dirty = true
                }
                self.media.prune(c, start);

                g.text(
                    bar.center_bottom() + vec2(0., 15.),
                    Align2::CENTER_CENTER,
                    format!("{:.0}%", t.cam.zoom * 100.),
                    FontId::monospace(11.),
                    Color32::GRAY,
                );
            });
        for t in &mut self.tabs {
            if !t.dirty && t.backup.is_some() {
                t.cleanup()
            }
        }
        if self.tabs.iter().any(|t| t.dirty) {
            c.request_repaint_after(Duration::from_secs(60).saturating_sub(self.timer.elapsed()))
        }
    }
}

fn setup(c: &Context) {
    let mut f = FontDefinitions::empty();
    for (name, data) in [
        (
            "mono",
            include_bytes!("../assets/JetBrainsMono-Regular.ttf").as_slice(),
        ),
        (
            "bold",
            include_bytes!("../assets/JetBrainsMono-Bold.ttf").as_slice(),
        ),
    ] {
        f.font_data
            .insert(name.into(), FontData::from_static(data).into());
    }
    for family in [
        FontFamily::Monospace,
        FontFamily::Proportional,
        FontFamily::Name("bold".into()),
    ] {
        f.families.insert(
            family.clone(),
            vec![if matches!(family, FontFamily::Name(_)) {
                "bold"
            } else {
                "mono"
            }
            .into()],
        );
    }
    c.set_fonts(f);
    c.set_visuals(Visuals::dark());
    c.options_mut(|o| {
        o.zoom_with_keyboard = false;
        o.preload_font_glyphs = false;
    });
    c.style_mut(|s| {
        s.visuals.selection.bg_fill = PRESSED;
        s.visuals.selection.stroke.color = AQUA;
        s.visuals.widgets.active.bg_fill = PRESSED;
        s.visuals.widgets.active.weak_bg_fill = PRESSED;
        s.visuals.widgets.active.bg_stroke.color = AQUA;
        s.visuals.widgets.hovered.weak_bg_fill = TINT;
        s.visuals.widgets.hovered.fg_stroke.color = AQUA;
        s.animation_time = 0.08;
    });
}

fn release_startup_pages() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn K32EmptyWorkingSet(process: *mut std::ffi::c_void) -> i32;
    }
    // SAFETY: o pseudo-handle do processo atual é válido durante a chamada.
    // A operação é opcional e não altera o limite de memória do processo.
    unsafe {
        K32EmptyWorkingSet(GetCurrentProcess());
    }
}
