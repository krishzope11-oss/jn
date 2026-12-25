# Glide

A fast, good-looking file explorer and settings hub for Windows 10 and 11, written in Rust. One `.exe`, no installer, no admin rights.

- **Files**: tabs, list and grid, thumbnails, preview pane, pinned folders. Folders load in the background, so the window never freezes.
- **Find anything** (`Ctrl+K`): files, folders and Windows settings in one box. Add `ext:pdf` to limit the file type.
- **Settings**: every common Windows settings page and classic tool, searchable in everyday words ("wallpaper", "mic", "slow boot").
- **Speed up**: switches that make Windows Explorer and menus quicker. Each one can be undone; the previous value is remembered.
- **Customize**: 9 themes, your own colours, font, sizes, corner roundness, and which parts are shown. Themes can be copied and shared as text.

## Use it instead of Windows Explorer

Turn on **Settings > Use Glide instead of Windows Explorer**. Folders, drives and `Win+E` then open in the Glide window that's already open. Glide copies itself to `%LOCALAPPDATA%\Programs\Glide` so this keeps working if you move the download. **Turn it off before deleting Glide**, or folders won't open.

Windows doesn't allow everything to be redirected: the Explorer icon on the taskbar (unpin it and pin Glide), programs that start `explorer.exe` themselves, and `Win+I` still open the Windows versions. The desktop and taskbar are part of Explorer and keep running.

Installed apps, startup apps, power, mouse, PC details and the look of Windows can be changed inside Glide. Other settings open their Windows page.

## Benchmark

**Speed up > Run benchmark** times Glide against Explorer and Settings on your own PC.

## If it doesn't start

Glide draws with OpenGL and switches to DirectX 12 by itself if that fails. Problems are written to `%APPDATA%\Glide\error.log`. To force one: `glide.exe --renderer directx` or `--renderer opengl`.

## Keys

| Key | Does |
| --- | --- |
| `Ctrl+K` | Find anything |
| Just type | Filter the open folder, `Enter` opens the first match |
| `Ctrl+T` / `Ctrl+W` / `Ctrl+Tab` | New, close, next tab |
| `Alt+←` `→` `↑` | Back, forward, up |
| `Ctrl+L` | Type a path |
| `F2`, `Delete`, `F5` | Rename, recycle, refresh |
| `Ctrl+Shift+N` | New folder |
| `Ctrl+H` | Show or hide hidden files |
| `Ctrl+1` to `Ctrl+4` | Switch page |

## Build on Windows

```powershell
winget install Rustlang.Rustup
winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

Open a new terminal in this folder:

```powershell
cargo build --release
```

The app is `target\release\glide.exe`. Run `cargo test` for the tests.

## Build on Linux for Windows

```bash
sudo apt install mingw-w64
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

Settings are kept in `%APPDATA%\Glide\config.json`. Before deleting Glide, use **Speed up > Undo everything Glide changed** to put your old Windows values back.
