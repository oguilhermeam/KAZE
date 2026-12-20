use super::*;
pub fn id() -> u64 {
    use std::sync::atomic::*;
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum Kind {
    Image,
    Text,
    Card,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: u64,
    pub kind: Kind,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub z: i64,
    pub text: String,
    pub color: [u8; 3],
    pub size: f32,
    pub bold: bool,
    pub fixed: bool,
    pub asset: String,
    #[serde(skip)]
    pub src: Option<Arc<Asset>>,
}
impl Item {
    pub fn new(kind: Kind, p: Pos2, text: String, w: f32, h: f32) -> Self {
        let card = kind == Kind::Card;
        Self {
            id: id(),
            kind,
            x: p.x - w / 2.,
            y: p.y - h / 2.,
            w,
            h,
            text,
            z: if card { -1 } else { 1 },
            size: 18.,
            bold: card,
            fixed: false,
            color: if card { AQUA_RGB } else { [235; 3] },
            asset: String::new(),
            src: None,
        }
    }
    pub fn rect(&self) -> Rect {
        Rect::from_min_size(pos2(self.x, self.y), vec2(self.w, self.h))
    }
    pub fn screen(&self, cam: Camera, r: Rect) -> Rect {
        Rect::from_min_size(
            cam.screen(r, self.rect().min),
            self.rect().size() * cam.zoom,
        )
    }
}
pub fn corners(r: Rect) -> [Pos2; 4] {
    [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
    ]
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Scene {
    pub cables: Vec<Cable>,
    pub items: Vec<Arc<Item>>,
}
pub enum Drag {
    Link(u64, usize, Option<u64>),
    Move,
    Resize(u64, usize, Rect),
    Box(Pos2),
}
#[derive(Default)]
pub struct Uid(pub Option<u64>);
impl Uid {
    pub fn get(&mut self) -> u64 {
        *self.0.get_or_insert_with(id)
    }
}
