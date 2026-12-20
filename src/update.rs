use super::*;
use semver::Version;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
};
use tempfile::NamedTempFile;
type Result<T> = std::result::Result<T, String>;
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const PIN: Option<&str> = option_env!("KAZE_REPOSITORY");
const LIMIT: u64 = 64 * 1024 * 1024;
fn err(e: impl ToString) -> String {
    e.to_string()
}
fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
fn source(s: &str) -> Option<String> {
    let s = s
        .trim()
        .trim_start_matches("https://github.com/")
        .trim_end_matches('/')
        .trim_end_matches(".git");
    let (owner, repo) = s.split_once('/')?;
    if [owner, repo].iter().all(|part| {
        !part.is_empty()
            && part.len() <= 100
            && *part != "."
            && *part != ".."
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
    }) {
        Some(s.into())
    } else {
        None
    }
}
#[derive(Default, Serialize, Deserialize)]
struct Prefs {
    #[serde(default)]
    auto: bool,
    #[serde(default)]
    repo: String,
    #[serde(default)]
    last: i64,
}
impl Prefs {
    fn path() -> PathBuf {
        PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("kaze/updates.json")
    }
    fn save(&self) -> Result<()> {
        let p = Self::path();
        let dir = p.parent().unwrap();
        fs::create_dir_all(dir).map_err(err)?;
        let mut f = NamedTempFile::new_in(dir).map_err(err)?;
        serde_json::to_writer(&mut f, self).map_err(err)?;
        f.persist(p).map_err(err)?;
        Ok(())
    }
    fn due(&self, time: i64) -> bool {
        self.auto
            && source(&self.repo).is_some()
            && (time < self.last || time.saturating_sub(self.last) >= 86400)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    Portable,
    Installed,
}
impl Mode {
    fn detect(exe: &Path) -> Self {
        if exe.with_file_name("kaze.installed").is_file() {
            Self::Installed
        } else {
            Self::Portable
        }
    }
    fn asset(self) -> &'static str {
        match self {
            Self::Installed => "KAZE-Setup.exe",
            Self::Portable => "KAZE.exe",
        }
    }
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    body: Option<String>,
    assets: Vec<AssetInfo>,
}
#[derive(Deserialize)]
struct AssetInfo {
    name: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}
struct Offer {
    version: Version,
    notes: String,
    url: String,
    hash: String,
    size: u64,
    mode: Mode,
}
fn select(repo: &str, mode: Mode, data: &[u8]) -> Result<Option<Offer>> {
    let release: Release =
        serde_json::from_slice(data).map_err(|_| "Invalid response from GitHub.")?;
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let tag = &release.tag_name;
    let version = Version::parse(tag.strip_prefix('v').unwrap_or(tag))
        .map_err(|_| "Invalid release tag. Use v1.2.3.")?;
    if !version.pre.is_empty()
        || !version.build.is_empty()
        || version <= Version::parse(CURRENT).unwrap()
    {
        return Ok(None);
    }
    let file = mode.asset();
    let a = release
        .assets
        .into_iter()
        .find(|a| a.name == file)
        .ok_or_else(|| format!("The release does not include {file}."))?;
    let url = format!("https://github.com/{repo}/releases/download/{tag}/{file}");
    if !a.browser_download_url.eq_ignore_ascii_case(&url) || a.size == 0 || a.size > LIMIT {
        return Err("Invalid package source or size.".into());
    }
    let hash = a
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("GitHub did not provide a valid SHA-256 digest.")?
        .to_ascii_lowercase();
    Ok(Some(Offer {
        version,
        notes: release
            .body
            .unwrap_or_default()
            .chars()
            .take(1200)
            .collect(),
        url: a.browser_download_url,
        hash,
        size: a.size,
        mode,
    }))
}

// Usa o curl do Windows, com validação TLS e sem shell nem arquivo .curlrc.
// O processo e o worker só existem enquanto a solicitação está em andamento.
fn fetch(url: &str, limit: u64, mut out: impl Write) -> Result<()> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetSystemDirectoryW(buf: *mut u16, len: u32) -> u32;
    }
    let mut buf = [0u16; 512];
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return Err("System directory unavailable.".into());
    }
    let curl = PathBuf::from(String::from_utf16(&buf[..n]).map_err(err)?).join("curl.exe");
    let mut child = Command::new(curl)
        .creation_flags(0x08000000)
        .args([
            "--disable",
            "--silent",
            "--fail",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-redirs",
            "5",
            "--connect-timeout",
            "10",
            "--max-time",
            if limit <= 2_097_152 { "25" } else { "180" },
            "--user-agent",
            concat!("KAZE/", env!("CARGO_PKG_VERSION")),
            "--url",
            url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Could not start Windows curl. {e}"))?;
    let count = io::copy(&mut child.stdout.take().unwrap().take(limit + 1), &mut out);
    if !matches!(&count,Ok(n) if *n<=limit) {
        let _ = child.kill();
    }
    let status = child.wait().map_err(err)?;
    if count.map_err(err)? > limit {
        return Err("Response exceeds the expected size.".into());
    }
    if !status.success() {
        return Err(format!("GitHub request failed (curl {}). Check your connection and make sure the public repository has a stable release.",status.code().unwrap_or(-1)));
    }
    Ok(())
}
fn verify(file: &Path, offer: &Offer) -> Result<()> {
    let mut f = fs::File::open(file).map_err(err)?;
    let mut hash = Sha256::new();
    let n = io::copy(&mut f, &mut hash).map_err(err)?;
    if n != offer.size || format!("{:x}", hash.finalize()) != offer.hash {
        return Err("Update canceled. Package size or SHA-256 verification failed.".into());
    }
    Ok(())
}
pub struct Package {
    file: tempfile::TempPath,
    offer: Offer,
}
fn download(offer: Offer) -> Result<Package> {
    let mut tmp = tempfile::Builder::new();
    tmp.prefix("KAZE-").suffix(".exe");
    let mut f = match offer.mode {
        Mode::Portable => tmp.tempfile_in(std::env::current_exe().map_err(err)?.parent().unwrap()),
        Mode::Installed => tmp.tempfile(),
    }
    .map_err(|e| format!("Cannot prepare download. Check write permissions. {e}"))?;
    fetch(&offer.url, offer.size, &mut f)?;
    f.as_file().sync_all().map_err(err)?;
    let file = f.into_temp_path();
    verify(&file, &offer)?;
    Ok(Package { file, offer })
}
// O Windows permite renomear o executável em uso. O arquivo baixado fica
// no mesmo volume e a cópia anterior é mantida para reversão.
fn replace(exe: &Path, file: tempfile::TempPath) -> Result<()> {
    let backup = exe.with_extension(format!("{CURRENT}.previous"));
    if backup.exists() {
        return Err(format!(
            "A backup already exists at {}. Move it and try again.",
            backup.display()
        ));
    }
    fs::rename(exe, &backup).map_err(err)?;
    if let Err(e) = file.persist_noclobber(exe) {
        fs::rename(&backup, exe)
            .map_err(|x| format!("Could not restore {}: {x}", backup.display()))?;
        return Err(err(e));
    }
    Ok(())
}
impl Package {
    pub fn apply(self) -> Result<()> {
        let exe = std::env::current_exe().map_err(err)?;
        if Mode::detect(&exe) != self.offer.mode {
            return Err("Installation type changed. Try again.".into());
        }
        verify(&self.file, &self.offer)?;
        match self.offer.mode {
            Mode::Portable => {
                replace(&exe, self.file)?;
                if let Err(e) = Command::new(&exe).spawn() {
                    let backup = exe.with_extension(format!("{CURRENT}.previous"));
                    fs::rename(&backup, &exe)
                        .map_err(|x| format!("Restore {}. {x}", backup.display()))?;
                    return Err(err(e));
                }
            }
            Mode::Installed => {
                let installer = self.file.keep().map_err(err)?;
                let res = Command::new(&installer)
                    .arg(format!("/DIR={}", exe.parent().unwrap().display()))
                    .arg("/NORESTART")
                    .spawn();
                if let Err(e) = res {
                    let _ = fs::remove_file(installer);
                    return Err(err(e));
                }
            }
        }
        Ok(())
    }
}

enum Response {
    Checked(Option<Offer>),
    Downloaded(Package),
}
#[derive(Default)]
pub struct Updates {
    prefs: Prefs,
    rx: Option<mpsc::Receiver<Result<Response>>>,
    silent: bool,
    pub pending: Option<Package>,
}
fn ask(text: String) -> bool {
    rfd::MessageDialog::new()
        .set_title("KAZE")
        .set_description(text)
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}
impl Updates {
    pub fn enabled() -> bool {
        PIN.and_then(source).is_some()
    }
    pub fn init(c: &Context) -> Self {
        let mut app = Self::default();
        if let Some(repo) = PIN.and_then(source) {
            app.prefs = fs::read(Prefs::path())
                .ok()
                .and_then(|s| serde_json::from_slice::<Prefs>(&s).ok())
                .filter(|p| p.repo == repo)
                .unwrap_or(Prefs {
                    repo,
                    ..Default::default()
                });
            if app.prefs.due(now()) {
                app.check(c, true)
            }
        }
        app
    }
    pub fn menu(&mut self, u: &mut Ui) {
        if !Self::enabled() {
            return;
        }
        u.separator();
        let label = if self.rx.is_some() {
            tr("Updating…", "Atualizando…")
        } else {
            tr("Check for Updates…", "Verificar atualizações…")
        };
        if u.add_enabled(self.rx.is_none(), Button::new(label))
            .clicked()
        {
            self.check(u.ctx(), false);
            u.close_menu()
        }
        if u.checkbox(
            &mut self.prefs.auto,
            tr("Check daily at startup", "Verificar diariamente ao iniciar"),
        )
        .changed()
        {
            if let Err(e) = self.prefs.save() {
                self.prefs.auto = !self.prefs.auto;
                notify(e)
            }
        }
    }
    fn start(&mut self, c: &Context, work: impl FnOnce() -> Result<Response> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let ctx = c.clone();
        std::thread::spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint()
        });
    }
    fn check(&mut self, c: &Context, silent: bool) {
        let Some(repo) = PIN.and_then(source) else {
            return;
        };
        self.silent = silent;
        self.prefs.last = now();
        let _ = self.prefs.save();
        self.start(c, move || {
            let mut data = vec![];
            fetch(
                &format!("https://api.github.com/repos/{repo}/releases/latest"),
                2_097_152,
                &mut data,
            )?;
            let mode = Mode::detect(&std::env::current_exe().map_err(err)?);
            Ok(Response::Checked(select(&repo, mode, &data)?))
        })
    }
    pub fn poll(&mut self, c: &Context) {
        let Some(rx) = &self.rx else { return };
        let reply = match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err(tr("Update interrupted.", "Atualização interrompida.").into()),
            Ok(v) => v,
        };
        self.rx = None;
        match reply {
            Err(e) => {
                if !self.silent {
                    notify(e)
                }
            }
            Ok(Response::Checked(None)) => {
                if !self.silent {
                    notify(tr(
                        "You have the latest version of KAZE.",
                        "O KAZE já está atualizado.",
                    ))
                }
            }
            Ok(Response::Checked(Some(o))) => {
                let text = format!(
                    "KAZE {CURRENT} → {}\nGitHub · {}\n{} ({:.1} MB)\n\n{}\n\n{}",
                    o.version,
                    self.prefs.repo,
                    o.mode.asset(),
                    o.size as f64 / 1e6,
                    o.notes,
                    tr("Download this update?", "Baixar esta atualização?")
                );
                if ask(text) {
                    self.silent = false;
                    self.start(c, move || Ok(Response::Downloaded(download(o)?)))
                }
            }
            Ok(Response::Downloaded(p)) => {
                let question = if p.offer.mode == Mode::Installed {
                    tr(
                        "Download verified. Close KAZE and open the installer?",
                        "Download verificado. Fechar o KAZE e abrir o instalador?",
                    )
                } else {
                    tr(
                        "Download verified. Replace and restart KAZE?",
                        "Download verificado. Substituir e reiniciar o KAZE?",
                    )
                };
                if ask(question.into()) {
                    self.pending = Some(p);
                    c.send_viewport_cmd(ViewportCommand::Close)
                }
            }
        }
    }
}

pub fn ask_save() -> bool {
    ask(tr(
        "Save this board before updating? Choosing No cancels the update.",
        "Salvar este board antes de atualizar? Escolher Não cancela a atualização.",
    )
    .into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn release(tag: &str, mode: Mode) -> Vec<u8> {
        let name = mode.asset();
        serde_json::to_vec(&serde_json::json!({"tag_name":tag,"prerelease":false,"draft":false,"assets":[{"name":name,"browser_download_url":format!("https://github.com/test/kaze/releases/download/{tag}/{name}"),"digest":format!("sha256:{:x}",Sha256::digest(b"test")),"size":4}]})).unwrap()
    }
    #[test]
    fn daily_opt_in() {
        let mut p = Prefs {
            auto: false,
            last: 100,
            repo: "test/kaze".into(),
        };
        assert!(!p.due(90000));
        p.auto = true;
        assert!(!p.due(86499));
        assert!(p.due(86500));
        assert_eq!(
            source("https://github.com/test/kaze.git").unwrap(),
            "test/kaze"
        );
        assert!(source("test/../../bad").is_none());
    }
    #[test]
    fn stable_and_matching_asset() {
        for mode in [Mode::Portable, Mode::Installed] {
            for t in ["0.0.1", "v99.0.0-beta.1", CURRENT] {
                assert!(select("test/kaze", mode, &release(t, mode))
                    .unwrap()
                    .is_none())
            }
            let data = release("v99.0.0", mode);
            assert!(select("other/repo", mode, &data).is_err());
            let o = select("test/kaze", mode, &data).unwrap().unwrap();
            let mut f = NamedTempFile::new().unwrap();
            f.write_all(b"test").unwrap();
            assert!(verify(f.path(), &o).is_ok());
            fs::write(f.path(), b"fail").unwrap();
            assert!(verify(f.path(), &o).is_err());
        }
        assert!(select(
            "test/kaze",
            Mode::Installed,
            &release("v99.0.0", Mode::Portable)
        )
        .is_err());
    }
    #[test]
    fn portable_backup() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("KAZE.exe");
        fs::write(&exe, b"old").unwrap();
        let mut file = NamedTempFile::new_in(dir.path()).unwrap();
        file.write_all(b"new").unwrap();
        replace(&exe, file.into_temp_path()).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"new");
        assert_eq!(
            fs::read(exe.with_extension(format!("{CURRENT}.previous"))).unwrap(),
            b"old"
        );
    }
}
