<p align="center"><img src="assets/SpyMesh_brand_assets/spymesh-banner-800x500.png" alt="SpyMesh — a lightweight 3D model viewer" width="560"></p>

# SpyMesh

A simple 3D viewer for **STL, 3MF and OBJ** files, in the spirit of macOS Quick Look:
open a file and rotate, zoom and pan the model. That's it.

Written in pure Rust (egui + OpenGL). Runs on macOS, Windows and Linux.

## Usage

- **Open**: drag a file onto the window, press `Cmd+O` / `Ctrl+O`, or use "Open With…" in Finder.
- **Rotate**: drag with the left mouse button.
- **Zoom**: mouse wheel or trackpad pinch.
- **Pan**: drag with the right mouse button (or Shift + drag).
- **Reset view**: double-click.

SpyMesh checks GitHub for a newer release when it starts and shows a notice if there is one
(the download opens in your browser). You can also check from **About** (on macOS, in the
SpyMesh menu: **About SpyMesh** / **Check for updates…**).

Colors in `.3mf` files are shown in the app, thumbnails and previews: standard 3MF materials and
the filament colors and painting from Bambu Studio / OrcaSlicer. Very dark colors are lightened a
little so the shape stays visible. Textures and PrusaSlicer's own color data are not read.

The window follows the system light/dark mode (`SPYMESH_THEME=light` or `dark` forces one).

## Languages

English, Portuguese, Spanish, French, Simplified Chinese and Italian. SpyMesh follows the system
language; to use another one, choose it in the About window. The Quick Look preview always follows
the system. All texts are in [`src/i18n.rs`](src/i18n.rs).

## Privacy

SpyMesh does not collect any data. There are no accounts, analytics, telemetry or crash reports.

- **Your files never leave your computer.** Models, thumbnails and previews are read and rendered
  locally; nothing is uploaded anywhere.
- **The only network request is the update check.** When the app starts (or when you click
  **Check for updates**), it asks GitHub's public API for the latest release of this
  repository. That request carries no information about you or your files: only the app
  version in the `User-Agent` header (`SpyMesh/<version>`). Like any web request, GitHub can see
  your IP address. If you're offline, the check simply fails silently and the app works the same.
- **The thumbnail and Quick Look extensions make no network requests at all**, and on macOS they
  run in Apple's sandbox with read-only access to the file being previewed.

The code is open source, so you can verify all of this: the update check is in
[`src/update.rs`](src/update.rs).

## Thumbnails in the file manager

SpyMesh also shows 3D thumbnails right in your file manager, without opening the app:

| System | Formats | How it's installed |
|---|---|---|
| macOS (Finder) | 3MF, OBJ¹ | Extension bundled in the app; active after opening SpyMesh once |
| Windows (Explorer) | STL, OBJ, 3MF | SpyMesh.exe registers it for your user on launch (no admin needed) |
| Linux (Nautilus, Nemo, Thunar…) | STL, OBJ, 3MF | The `.deb` package installs the thumbnailer |

¹ On macOS, STL and OBJ already have thumbnails from the system, which take precedence.

On macOS, **.3mf** files also get an interactive 3D preview in **Quick Look** (space bar) and in
Finder's **Gallery view**: drag to rotate, scroll or pinch to zoom (no Option/Alt needed),
Shift + drag to pan, and the ⟲ button to reset the view.

If old thumbnails keep showing up, clear the cache:
- macOS: `qlmanage -r cache && killall Finder`
- Windows: Disk Cleanup → "Thumbnails"
- Linux: `rm -rf ~/.cache/thumbnails`

On Windows, right-clicking an STL, OBJ or 3MF file also shows **Open in SpyMesh**, whatever app is the default for that file type. On Windows 11 it's under
**Show more options**.

To remove the registration on Windows (thumbnails and menu item): `spymesh.exe --unregister-thumbnails`.

To render a thumbnail from the command line:

```bash
spymesh --thumbnail model.3mf thumbnail.png 512
```

## Download

Installers are available on the [Releases](../../releases) page.

> The macOS app is not signed yet. The first time you open it, macOS will block it:
> go to **System Settings → Privacy & Security** and click **Open Anyway**
> (on older macOS versions, right-click SpyMesh → **Open** → **Open**).

## Building

Requires [Rust](https://rustup.rs).

```bash
cargo run --release -- path/to/model.stl
```

To build the `.app`/`.dmg` on macOS (including the Finder extensions):

```bash
cargo install cargo-packager --locked
scripts/package-macos.sh
```

On Windows/Linux:

```bash
cargo build --release
cargo packager --release
```

On Linux, install these first: `libgtk-3-dev libxkbcommon-dev libgl1-mesa-dev libwayland-dev`.

## Contributing and releases

Every push to `main` and every pull request is tested and packaged on macOS, Windows and Linux
by GitHub Actions; the installers are attached to the run as artifacts.

Releases are made by the maintainer only: bump `version` in `Cargo.toml`, then push a matching
tag (`git tag v0.2.0 && git push origin v0.2.0`). The same workflow builds everything and
publishes a GitHub Release with the installers. Only the maintainer can create `v*` tags.

## Brand

The logo lives in [`assets/SpyMesh_brand_assets`](assets/SpyMesh_brand_assets) (SVG and PNG). The per-platform
icons (`assets/icon.icns`, `assets/icon.ico`, `assets/icon-*.png`) and the Windows installer images
(`assets/installer/`) are generated from `spymesh-icon.svg`.

## License

MIT
