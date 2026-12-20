use super::*;
use std::{
    fs::File,
    io::{Cursor, Read, Write},
    sync::{mpsc::*, Mutex},
};
pub type Archive = Arc<Mutex<zip::ZipArchive<File>>>;
pub enum Source {
    Disk(tempfile::TempPath),
    Zip(Archive),
}
pub struct Asset {
    pub name: String,
    pub source: Source,
}
impl Asset {
    pub fn bytes(&self) -> std::io::Result<Vec<u8>> {
        match &self.source {
            Source::Disk(p) => std::fs::read(p),
            Source::Zip(a) => {
                let mut buf = vec![];
                a.lock()
                    .unwrap()
                    .by_name(&self.name)?
                    .take(256 * 1024 * 1024 + 1)
                    .read_to_end(&mut buf)?;
                if buf.len() > 256 * 1024 * 1024 {
                    return Err(std::io::Error::other(tr(
                        "This image exceeds the 256 MiB limit.",
                        "Imagem maior que 256 MiB",
                    )));
                }
                Ok(buf)
            }
        }
    }
}
pub enum Job {
    Import(u64, Pos2, Vec<PathBuf>),
    Load(Arc<Asset>),
}
pub enum Reply {
    Batch(u64, Vec<Item>),
    Pixels(String, ColorImage, ColorImage),
    Error(String),
}
struct Cache {
    seen: Instant,
    tex: Option<(TextureHandle, TextureHandle)>,
}
pub struct Media {
    pub tx: Sender<Job>,
    pub rx: Receiver<Reply>,
    cache: HashMap<String, Cache>,
    pub held: bool,
}
pub fn import(name: String, data: Vec<u8>, p: Pos2) -> Result<Item, String> {
    if data.len() > 256 * 1024 * 1024 {
        return Err(tr(
            "This image exceeds the 256 MiB limit.",
            "Imagem maior que 256 MiB",
        )
        .into());
    }
    let fmt = image::guess_format(&data).map_err(|_| name.clone())?;
    let ext = match fmt {
        image::ImageFormat::Png => "png",
        image::ImageFormat::Jpeg => "jpg",
        image::ImageFormat::Gif => "gif",
        image::ImageFormat::WebP => "webp",
        image::ImageFormat::Bmp => "bmp",
        _ => return Err(name),
    };
    let (w, h) = image::ImageReader::with_format(Cursor::new(&data), fmt)
        .into_dimensions()
        .map_err(|e| e.to_string())?;
    if w == 0 || h == 0 || w as u64 * h as u64 > 120_000_000 {
        return Err(name);
    }
    let key = format!("assets/{}.{}", blake3::hash(&data), ext);
    let mut tmp = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
    tmp.write_all(&data).map_err(|e| e.to_string())?;
    let width = (w as f32).clamp(60., 400.);
    let mut i = Item::new(Kind::Image, p, name, width, width * h as f32 / w as f32);
    i.asset = key.clone();
    i.src = Some(Arc::new(Asset {
        name: key,
        source: Source::Disk(tmp.into_temp_path()),
    }));
    Ok(i)
}
pub fn decode(a: &Asset) -> Result<Reply, String> {
    let data = a.bytes().map_err(|e| e.to_string())?;
    let mut reader = image::ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(512 * 1024 * 1024);
    reader.limits(limits);
    let mut im = reader.decode().map_err(|e| e.to_string())?;
    if im.width().max(im.height()) > 2048 {
        im = im.thumbnail(2048, 2048)
    }
    let pixels = |im: image::DynamicImage| {
        ColorImage::from_rgba_unmultiplied(
            [im.width() as usize, im.height() as usize],
            &im.into_rgba8(),
        )
    };
    let thumb = pixels(im.thumbnail(256, 256));
    Ok(Reply::Pixels(a.name.clone(), pixels(im), thumb))
}
fn clipboard() -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    if let Ok(paths) = cb.get().file_list() {
        if !paths.is_empty() {
            return files(paths);
        }
    }
    let im = cb.get_image().map_err(|e| e.to_string())?;
    let mut out = vec![];
    image::write_buffer_with_format(
        &mut Cursor::new(&mut out),
        &im.bytes,
        im.width as u32,
        im.height as u32,
        image::ExtendedColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .map_err(|e| e.to_string())?;
    Ok(vec![(
        format!(
            "Pasted image {}.png",
            chrono::Local::now().format("%Y%m%d%H%M%S")
        ),
        out,
    )])
}
fn files(paths: Vec<PathBuf>) -> Result<Vec<(String, Vec<u8>)>, String> {
    paths
        .into_iter()
        .map(|p| {
            Ok((
                p.file_name().unwrap_or_default().to_string_lossy().into(),
                std::fs::read(p).map_err(|e| e.to_string())?,
            ))
        })
        .collect()
}
impl Media {
    pub fn new(c: Context) -> Self {
        let (tx, jobs) = channel();
        let (out, rx) = sync_channel(2);
        // O único worker dorme em recv e acorda a janela quando há resultado.
        std::thread::spawn(move || {
            while let Ok(job) = jobs.recv() {
                let reply = match job {
                    Job::Load(a) => decode(&a),
                    Job::Import(uid, mut p, paths) => {
                        let list = if paths.is_empty() {
                            clipboard()
                        } else {
                            files(paths)
                        };
                        list.and_then(|list| {
                            let mut batch = vec![];
                            for (name, data) in list {
                                let i = import(name, data, p)?;
                                p.x += i.w + 24.;
                                batch.push(i)
                            }
                            Ok(Reply::Batch(uid, batch))
                        })
                    }
                };
                if out.send(reply.unwrap_or_else(Reply::Error)).is_err() {
                    break;
                }
                c.request_repaint();
            }
        });
        Self {
            tx,
            rx,
            cache: Default::default(),
            held: false,
        }
    }
    pub fn upload(&mut self, c: &Context, k: String, b: ColorImage, s: ColorImage) {
        if let Some(v) = self.cache.get_mut(&k) {
            v.tex = Some((
                c.load_texture("full", b, TextureOptions::LINEAR),
                c.load_texture("thumb", s, TextureOptions::LINEAR),
            ))
        }
    }
    pub fn texture(&mut self, i: &Item, small: bool) -> Option<TextureId> {
        let v = self.cache.entry(i.asset.clone()).or_insert_with(|| {
            if let Some(a) = &i.src {
                let _ = self.tx.send(Job::Load(a.clone()));
            }
            Cache {
                seen: Instant::now(),
                tex: None,
            }
        });
        v.seen = Instant::now();
        v.tex
            .as_ref()
            .map(|t| if small { t.1.id() } else { t.0.id() })
    }
    pub fn prune(&mut self, c: &Context, start: Instant) {
        self.cache.retain(|_, v| {
            if v.seen >= start {
                return true;
            }
            let life = Duration::from_secs(6).saturating_sub(v.seen.elapsed());
            if life.is_zero() {
                return false;
            }
            c.request_repaint_after(life);
            true
        });
    }
}
