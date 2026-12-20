use super::*;
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    sync::Mutex,
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Serialize, Deserialize)]
struct Document {
    version: u32,
    camera: Camera,
    #[serde(flatten)]
    scene: Scene,
}
pub fn save(t: &Tab, path: &Path) -> Result<()> {
    // No mesmo volume, persist substitui o destino numa única operação.
    // Nenhum erro de leitura, compressão ou flush trunca a versão anterior.
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    let mut zip = ZipWriter::new(tmp.as_file_mut());
    let opt = SimpleFileOptions::default();
    zip.start_file(
        "board.json",
        opt.compression_method(CompressionMethod::Deflated),
    )?;
    serde_json::to_writer(
        &mut zip,
        &Document {
            version: 1,
            camera: t.cam,
            scene: t.scene.clone(),
        },
    )?;
    let mut seen = HashSet::new();
    for i in &t.scene.items {
        if i.kind == Kind::Image && seen.insert(&i.asset) {
            let a = i
                .src
                .as_ref()
                .ok_or(tr("The original image is missing.", "Imagem sem origem"))?;
            zip.start_file(&i.asset, opt.compression_method(CompressionMethod::Stored))?;
            zip.write_all(&a.bytes()?)?;
        }
    }
    zip.finish()?.sync_all()?;
    tmp.persist(path)?;
    Ok(())
}
pub fn open(path: &Path) -> Result<Tab> {
    // O Windows impede a substituição atômica de um ZIP ainda aberto.
    // Uma cópia privada no disco mantém os assets lazy e libera o destino.
    let mut snapshot = tempfile::tempfile()?;
    std::io::copy(&mut File::open(path)?, &mut snapshot)?;
    let mut zip = ZipArchive::new(snapshot)?;
    let mut json = String::new();
    zip.by_name("board.json")?
        .take(32 * 1024 * 1024)
        .read_to_string(&mut json)?;
    let Document {
        version,
        camera,
        mut scene,
    } = serde_json::from_str(&json)?;
    if version != 1
        || !(0.1..=4.).contains(&camera.zoom)
        || camera.x.abs().max(camera.y.abs()) > 1e9
    {
        return Err(tr(
            "Unsupported file version or invalid canvas view.",
            "Versão ou câmera inválida",
        )
        .into());
    }
    // O ZIP segue aberto. Só o worker acessa pixels quando entram na tela.
    let arc = Arc::new(Mutex::new(zip));
    let mut ids = HashMap::new();
    for item in &mut scene.items {
        let i = Arc::make_mut(item);
        if i.z.unsigned_abs() > 1_000_000_000
            || i.w <= 0.
            || i.h <= 0.
            || i.x.abs().max(i.y.abs()).max(i.w).max(i.h) > 1e9
            || !(1.0..=144.).contains(&i.size)
        {
            return Err(tr("Invalid board item.", "Item inválido").into());
        }
        let new = id();
        if ids.insert(i.id, new).is_some() {
            return Err(tr("Duplicate item ID.", "ID duplicado").into());
        }
        i.id = new;
        if i.kind == Kind::Image {
            if !i.asset.starts_with("assets/")
                || i.asset.contains("..")
                || arc.lock().unwrap().by_name(&i.asset)?.size() > 256 * 1024 * 1024
            {
                return Err(tr("Invalid image data.", "Imagem inválida").into());
            }
            i.src = Some(Arc::new(Asset {
                name: i.asset.clone(),
                source: Source::Zip(arc.clone()),
            }));
        }
    }
    for w in &mut scene.cables {
        if w.from_side > 3 || w.to_side > 3 {
            return Err(tr("Invalid connection point.", "Lado inválido").into());
        }
        w.id = id();
        w.from_id = *ids
            .get(&w.from_id)
            .ok_or(tr("The connection source is missing.", "Origem inválida"))?;
        w.to_id = *ids.get(&w.to_id).ok_or(tr(
            "The connection destination is missing.",
            "Destino inválido",
        ))?;
    }
    scene.items.sort_by_key(|i| i.z);
    let mut t = Tab {
        scene,
        cam: camera,
        path: Some(path.into()),
        ..Tab::default()
    };
    t.hist.init(&t.scene);
    Ok(t)
}
pub fn notify(s: impl ToString) {
    rfd::MessageDialog::new()
        .set_title("KAZE")
        .set_description(s.to_string())
        .show();
}
fn recovery() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("kaze/recovery")
}
pub fn recover() -> Vec<Tab> {
    let mut tabs = vec![];
    if let Ok(dir) = fs::read_dir(recovery()) {
        for e in dir.flatten() {
            let path = e.path();
            if !is_board(&path) {
                continue;
            }
            if let Ok(f) = File::create(path.with_extension("lock")) {
                if f.try_lock().is_err() {
                    continue;
                }
                drop(f);
                match open(&path) {
                    Ok(mut t) => {
                        t.path = None;
                        t.dirty = true;
                        t.hist.saved = id();
                        t.backup = Some(path);
                        t.lock_backup();
                        tabs.push(t)
                    }
                    Err(e) => notify(e),
                }
            }
        }
    }
    tabs
}
impl Tab {
    fn lock_backup(&mut self) {
        self.lock = self
            .backup
            .as_ref()
            .and_then(|p| File::create(p.with_extension("lock")).ok())
            .filter(|f| f.try_lock().is_ok())
    }
    pub fn cleanup(&mut self) {
        self.lock = None;
        if let Some(p) = self.backup.take() {
            let _ = fs::remove_file(p.with_extension("lock"));
            let _ = fs::remove_file(p);
        }
        self.recovered = None;
    }
    pub fn autosave(&mut self) -> Result<()> {
        if !self.dirty {
            self.cleanup();
            return Ok(());
        }
        if self.recovered == Some(self.hist.rev) && self.edit.is_none() {
            return Ok(());
        }
        fs::create_dir_all(recovery())?;
        let p = self.backup.clone().unwrap_or_else(|| {
            recovery().join(format!(
                "{}-{}-{}.kaze",
                std::process::id(),
                id(),
                chrono::Utc::now().timestamp_micros()
            ))
        });
        let mut copy = Tab {
            scene: self.scene.clone(),
            cam: self.cam,
            ..Default::default()
        };
        if let Some(e) = &self.edit {
            if let Some(i) = copy.scene.items.iter_mut().find(|i| i.id == e.id) {
                Arc::make_mut(i).text = e.text.clone()
            }
        }
        self.lock = None;
        let result = save(&copy, &p);
        self.backup = Some(p);
        self.lock_backup();
        result?;
        self.recovered = if self.edit.is_some() {
            None
        } else {
            Some(self.hist.rev)
        };
        Ok(())
    }
    // O primeiro salvamento de um arquivo legado sempre passa por Salvar como.
    pub fn suggested_path(&self) -> PathBuf {
        self.path
            .clone()
            .unwrap_or_else(|| PathBuf::from(tr("Untitled", "Sem título")))
            .with_extension("kaze")
    }
    pub fn store(&mut self, as_new: bool) -> bool {
        let path = if as_new || !self.path.as_deref().is_some_and(is_kaze) {
            let suggested = self.suggested_path();
            let mut picker = dialog().set_file_name(
                suggested
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or(tr("Untitled.kaze", "Sem título.kaze")),
            );
            if let Some(dir) = suggested.parent().filter(|p| !p.as_os_str().is_empty()) {
                picker = picker.set_directory(dir);
            }
            picker.save_file()
        } else {
            self.path.clone()
        };
        let Some(mut p) = path else { return false };
        if !is_kaze(&p) {
            p.set_extension("kaze");
            if p.exists() {
                notify(tr("A .kaze file with this name already exists. Select the existing file to replace it.","Já existe um arquivo .kaze com esse nome. Selecione o arquivo diretamente para substituí-lo."));
                return false;
            }
        }
        match save(self, &p) {
            Ok(()) => {
                self.path = Some(p);
                self.hist.saved = self.hist.rev;
                self.dirty = false;
                self.cleanup();
                true
            }
            Err(e) => {
                notify(e);
                false
            }
        }
    }
    pub fn confirm(&mut self) -> bool {
        if !self.dirty {
            return true;
        }
        let title = self
            .path
            .as_deref()
            .and_then(Path::file_name)
            .and_then(|s| s.to_str())
            .unwrap_or(tr("Untitled", "Sem título"));
        match rfd::MessageDialog::new()
            .set_title("KAZE")
            .set_description(if portuguese() {
                format!("Salvar alterações em “{title}”?")
            } else {
                format!("Save changes to “{title}”?")
            })
            .set_buttons(rfd::MessageButtons::YesNoCancel)
            .show()
        {
            rfd::MessageDialogResult::Yes => self.store(false),
            rfd::MessageDialogResult::No => true,
            _ => false,
        }
    }
}
pub fn dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("KAZE", &["kaze"])
}
pub fn associate() -> Result<()> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let exe = std::env::current_exe()?.display().to_string();
    let root = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Classes")?
        .0;
    for (key, value) in [
        (".kaze", "KAZE.Board".into()),
        ("KAZE.Board", "KAZE".into()),
        (r"KAZE.Board\DefaultIcon", format!(r#""{exe}",0"#)),
        (r"KAZE.Board\shell\open\command", format!(r#""{exe}" "%1""#)),
    ] {
        root.create_subkey(key)?.0.set_value("", &value)?
    }
    Ok(())
}
