<p align="center"><img src="assets/icon.png" width="84" alt="KAZE icon"></p>

# KAZE

*Let your ideas flow like the wind.*

KAZE is a lightweight, open-source moodboard for Windows. Drop reference images onto an infinite canvas, add notes and title cards, and draw curved connections between ideas. Your board and its original images travel together in one `.kaze` file. You can work offline without an account.

![KAZE showing the Tidal Study board with a coastal illustration, a color palette, a second reference image and art direction notes](docs/kaze.jpg)

[Open the example board from this screenshot](docs/Tidal%20Study.kaze) · [Keyboard shortcuts](#keyboard-shortcuts) · [Memory use](#memory-use) · [Build from source](#build-from-source)

## Getting started

KAZE runs on 64-bit Windows 10 and 11 with an OpenGL-capable graphics driver.

| Edition | How to use it |
| --- | --- |
| Portable | Run `KAZE.exe` from a writable folder. The interface is in English. Choose **File → Open .kaze files with KAZE** if you want to associate the extension with this copy. |
| Installer | Run `KAZE-Setup.exe` and choose English (default) or Brazilian Portuguese. Your choice also sets the app language. Setup installs for your Windows account, adds a Start menu shortcut and offers file association and a desktop shortcut. |

**Try a small board in under a minute.** Drag an image into KAZE or paste it with **Ctrl+V**. Double-click an empty spot to write a note. Press **C** to make a title card. Drag a dot on the edge of the card to the image to connect them. Press **Ctrl+S** to save the board.

Drag the background to pan. Hold **Ctrl** and scroll to zoom around the pointer. Select a note, card or connection to change its color. Double-click an image name to rename it on the board. Each tab has its own view and 200 levels of undo history.

## Keyboard shortcuts

| Action | Shortcut |
| --- | --- |
| New board, open, save, save as | Ctrl+T, Ctrl+O, Ctrl+S, Ctrl+Shift+S |
| Close tab, next tab, previous tab | Ctrl+W, Ctrl+Tab, Ctrl+Shift+Tab |
| Pan | Drag the background, middle-drag or hold Space and drag |
| Scroll vertically or horizontally | Scroll or Shift+scroll |
| Zoom, fit to content, toggle full screen | Ctrl+scroll, Ctrl+0, F11 |
| Add a note or title card | T or C |
| Select an area, toggle an item, select all | Shift+drag the background, Ctrl+click, Ctrl+A |
| Copy, cut, paste, duplicate, delete | Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+D, Delete |
| Nudge by 1 or 10 canvas units | Arrow keys or Shift+arrow keys |
| Resize an image freely | Shift+drag a corner |
| Undo or redo | Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z |

## Files and recovery

A `.kaze` board is a ZIP archive containing `board.json` and the original images in `assets/`. Identical images share one stored asset. KAZE writes a temporary file before replacing the previous save. You can still open legacy `.obo` boards. The first save prompts you to create a `.kaze` copy and leaves the original untouched.

KAZE supports PNG, JPEG, WebP, BMP and the first frame of a GIF. Imports are limited to 256 MiB and 120 megapixels per image. Display previews use up to 2,048 pixels on their longest side. Temporary files keep the original image data available during editing.

Every 60 seconds, KAZE checks for unsaved changes and writes recovery copies under `%APPDATA%\kaze\recovery`. After an interruption, recovered boards open in unsaved tabs so you can choose where to save them. This folder is also used by the portable edition.

## Memory use

Measured on Windows 10 with the x64 release build, one empty board and a 1,152 × 740 window. Each of three launches had a five-second warm-up followed by ten one-second samples. Values below use decimal MB.

| Metric | Run 1 | Run 2 | Run 3 |
| --- | ---: | ---: | ---: |
| Mean resident RAM, including shared pages | 12.24 | 10.60 | 10.58 |
| Peak resident RAM since launch | 98.00 | 75.35 | 77.41 |
| Private committed memory at the end | 104.88 | 92.57 | 94.64 |

The working set measures pages currently resident in RAM. Private commit measures memory Windows has committed to the process. On an empty launch, KAZE asks Windows to trim the working set once after OpenGL initialization, then redraws. Pages can return as you work. Graphics drivers, display scaling, board contents and recent activity all affect these numbers.

Run `./measure-ram.ps1` in PowerShell after building the release executable to repeat the measurement. Leave the test windows untouched until the script closes them.

## How it works

| Component | Implementation |
| --- | --- |
| Desktop UI | Rust 2021, eframe and egui with the Glow OpenGL backend |
| Canvas | World coordinates, viewport culling, a single mesh for the dotted grid and cubic Bézier connections |
| Images | The image crate, a single worker thread, thumbnail textures and eviction after six seconds out of view |
| Storage | Serde, JSON, ZIP, BLAKE3 content hashes and tempfile |
| Windows integration | arboard, rfd, winreg, winres and Inno Setup |
| Typography | Embedded JetBrains Mono Regular and Bold |

KAZE redraws in response to input, completed background work and scheduled tasks. The image worker waits on a channel between jobs. There is no background service.

## Build from source

Install stable Rust with the MSVC toolchain, Visual Studio Build Tools with Desktop development with C++, and the Windows SDK. From the project root, run the following commands in PowerShell.

```powershell
cargo build --release --locked
cargo test --locked
.\target\release\kaze.exe ".\docs\Tidal Study.kaze"
```

The optional clipboard test uses a separate Windows window station to avoid changing your clipboard. Run `cargo test --locked -- --include-ignored` if your account can create one.

To build both Windows editions, install Inno Setup 6.7.4 and run `.\package.ps1`. Use `-Compiler` to specify a custom path to `ISCC.exe`. The script writes the portable executable, the installer and SHA-256 checksums to `dist\`.

### Optional GitHub Releases support

This distribution has no configured release repository. Update controls stay hidden and KAZE makes no update requests. To enable them for your own distribution, build with a public repository you control.

```powershell
.\package.ps1 -Repository "OWNER/REPOSITORY"
```

For each release, increment the version in `Cargo.toml`, refresh `Cargo.lock` with `cargo build`, run the packaging script again and publish a stable GitHub release with a matching tag such as `v0.1.1`. Upload **KAZE.exe** and **KAZE-Setup.exe** with those exact names. A build without a repository needs to be replaced manually once to join an update channel.

Configured builds offer **File → Check for Updates** and an optional daily check at startup. Automatic checks are off by default. The app asks before downloading and again before applying an update. It uses Windows curl over HTTPS, checks the package size and SHA-256 digest reported by GitHub, and rejects prereleases. These checks rely on the security of the configured GitHub repository. They do not provide independent publisher authentication.

The portable edition replaces the executable in place, keeps a versioned backup and restarts. The installed edition opens the setup wizard. Save modified boards when prompted or cancel the update.

## License

KAZE is released by Kazenji Company under the [MIT License](LICENSE). You are free to use, study, modify, fork, redistribute and sell the software, including your own modified versions. Keep the copyright and license notice with copies or substantial portions of the software.

JetBrains Mono is distributed under the [SIL Open Font License](assets/OFL.txt). Third-party dependencies retain their own licenses.
