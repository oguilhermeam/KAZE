use super::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ffi::c_void;
type Handle = *mut c_void;
type SubclassProc = unsafe extern "system" fn(Handle, u32, usize, isize, usize, usize) -> isize;
#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(hwnd: Handle, proc: SubclassProc, id: usize, data: usize) -> i32;
    fn RemoveWindowSubclass(hwnd: Handle, proc: SubclassProc, id: usize) -> i32;
    fn DefSubclassProc(hwnd: Handle, msg: u32, wp: usize, lp: isize) -> isize;
}

// O winit mantém WS_CAPTION para o gerenciamento de janelas. Com uma
// região arredondada, DefWindowProc pode pintar a moldura clássica sobre
// o canvas ao desativar a janela, inclusive dentro do loop modal do rfd.
unsafe extern "system" fn custom_frame(
    hwnd: Handle,
    msg: u32,
    wp: usize,
    lp: isize,
    id: usize,
    _data: usize,
) -> isize {
    const WM_NCDESTROY: u32 = 0x0082;
    const WM_NCPAINT: u32 = 0x0085;
    const WM_NCACTIVATE: u32 = 0x0086;
    match msg {
        WM_NCPAINT => 0,
        // -1 preserva a notificação de foco do winit sem pintar a área não cliente.
        WM_NCACTIVATE => DefSubclassProc(hwnd, msg, wp, -1),
        WM_NCDESTROY => {
            RemoveWindowSubclass(hwnd, custom_frame, id);
            DefSubclassProc(hwnd, msg, wp, lp)
        }
        _ => DefSubclassProc(hwnd, msg, wp, lp),
    }
}

pub fn install(cc: &eframe::CreationContext<'_>) {
    if let Ok(handle) = cc.window_handle() {
        if let RawWindowHandle::Win32(win) = handle.as_raw() {
            // SAFETY: registro no thread criador, só no HWND principal.
            // A função é estática e não retém referências ao estado Rust.
            unsafe {
                SetWindowSubclass(win.hwnd.get() as Handle, custom_frame, 1, 0);
            }
        }
    }
}

#[link(name = "user32")]
extern "system" {
    fn SetWindowRgn(window: Handle, region: Handle, redraw: i32) -> i32;
    fn GetWindowRect(window: Handle, rect: *mut [i32; 4]) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateRoundRectRgn(
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
        width: i32,
        height: i32,
    ) -> Handle;
    fn DeleteObject(obj: Handle) -> i32;
}

// Região simples do Windows, sem superfície transparente. O Windows passa a
// ser dono da região se SetWindowRgn retornar sucesso.
pub fn corners(c: &Context, frame: &eframe::Frame) {
    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win) = handle.as_raw() else {
        return;
    };
    let hwnd = win.hwnd.get() as Handle;
    let square =
        c.input(|i| i.viewport().maximized == Some(true) || i.viewport().fullscreen == Some(true));
    let mut rect = [0; 4];
    // SAFETY: o handle pertence à janela ativa e RECT são quatro LONGs.
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return;
    }
    let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
    if w < 1 || h < 1 {
        return;
    }
    let diameter = if square {
        0
    } else {
        (16. * c.pixels_per_point()).round() as i32
    };
    let id = Id::new("window_region");
    let key = (w, h, diameter);
    if c.data(|d| d.get_temp::<(i32, i32, i32)>(id)) == Some(key) {
        return;
    }
    unsafe {
        let region = if square {
            std::ptr::null_mut()
        } else {
            CreateRoundRectRgn(0, 0, w + 1, h + 1, diameter, diameter)
        };
        if !square && region.is_null() {
            return;
        }
        if SetWindowRgn(hwnd, region, 1) == 0 {
            if !region.is_null() {
                DeleteObject(region);
            }
            return;
        }
    }
    c.data_mut(|d| d.insert_temp(id, key));
}

pub fn resize(c: &Context) {
    use egui::ResizeDirection::*;
    let Some(p) = c.pointer_hover_pos() else {
        return;
    };
    if c.input(|i| i.viewport().maximized == Some(true) || i.viewport().fullscreen == Some(true)) {
        return;
    }
    let r = c.screen_rect();
    let edge = |a: f32, b: f32| {
        if a < 5. {
            -1
        } else if b < 5. {
            1
        } else {
            0
        }
    };
    let (dir, cursor) = match (
        edge(p.x - r.left(), r.right() - p.x),
        edge(p.y - r.top(), r.bottom() - p.y),
    ) {
        (-1, -1) => (NorthWest, CursorIcon::ResizeNwSe),
        (1, 1) => (SouthEast, CursorIcon::ResizeNwSe),
        (-1, 1) => (SouthWest, CursorIcon::ResizeNeSw),
        (1, -1) => (NorthEast, CursorIcon::ResizeNeSw),
        (-1, 0) => (West, CursorIcon::ResizeHorizontal),
        (1, 0) => (East, CursorIcon::ResizeHorizontal),
        (0, 1) => (South, CursorIcon::ResizeVertical),
        (0, -1) => (North, CursorIcon::ResizeVertical),
        _ => return,
    };
    c.set_cursor_icon(cursor);
    if c.input(|i| i.pointer.primary_pressed()) {
        c.send_viewport_cmd(ViewportCommand::BeginResize(dir))
    }
}

pub fn caption(u: &mut Ui, area: Rect) {
    let c = u.ctx().clone();
    let (max, full) = c.input(|i| {
        (
            i.viewport().maximized.unwrap_or(false),
            i.viewport().fullscreen.unwrap_or(false),
        )
    });
    let toggle = || {
        c.send_viewport_cmd(if full {
            ViewportCommand::Fullscreen(false)
        } else {
            ViewportCommand::Maximized(!max)
        })
    };
    let drag = u.interact(area, Id::new("move_window"), Sense::click_and_drag());
    if drag.double_clicked() {
        toggle()
    } else if drag.drag_started() {
        c.send_viewport_cmd(ViewportCommand::StartDrag)
    }
    for i in 0..3 {
        let b = Rect::from_min_size(
            area.right_top() + vec2(i as f32 * 44., 0.),
            vec2(44., area.height()),
        );
        let button = u.interact(b, Id::new(("window", i)), Sense::click());
        let p = b.center();
        let g = u.painter();
        if button.hovered() {
            g.rect_filled(
                b,
                0.,
                if i == 2 {
                    PRESSED
                } else {
                    Color32::from_gray(52)
                },
            );
        }
        let s = Stroke::new(1_f32, Color32::from_gray(218));
        match i {
            0 => {
                g.line_segment([p - vec2(5., 0.), p + vec2(5., 0.)], s);
                if button.clicked() {
                    c.send_viewport_cmd(ViewportCommand::Minimized(true))
                }
            }
            1 => {
                if max || full {
                    g.rect_stroke(
                        Rect::from_center_size(p + vec2(-1., 1.), Vec2::splat(9.)),
                        1.,
                        s,
                        StrokeKind::Inside,
                    );
                    g.add(Shape::line(
                        vec![p + vec2(-3., -5.), p + vec2(5., -5.), p + vec2(5., 3.)],
                        s,
                    ));
                } else {
                    g.rect_stroke(
                        Rect::from_center_size(p, Vec2::splat(11.)),
                        1.,
                        s,
                        StrokeKind::Inside,
                    );
                }
                if button.clicked() {
                    toggle()
                }
            }
            _ => {
                for y in [-5., 5.] {
                    g.line_segment([p - vec2(5., y), p + vec2(5., y)], s);
                }
                if button.clicked() {
                    c.send_viewport_cmd(ViewportCommand::Close)
                }
            }
        }
    }
}
