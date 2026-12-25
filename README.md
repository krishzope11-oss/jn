# Glide

A fast, good-looking file explorer and settings hub for Windows 10 and 11, written in Rust. One `.exe`, no installer, no admin rights.

- **Files**: tabs, list and grid, thumbnails, preview pane, pinned folders. Folders load in the background, so the window never freezes.
- **Find anything** (`Ctrl+K`): files, folders and Windows settings in one box. Add `ext:pdf` to limit the file type.
- **Settings**: every common Windows settings page and classic tool, searchable in everyday words ("wallpaper", "mic", "slow boot").
- **Speed up**: switches that make Windows Explorer and menus quicker. Each one can be undone; the previous value is remembered.
- **Customize**: 9 themes, your own colours, font, sizes, corner roundness, and which parts are shown. Themes can be copied and shared as text.

Glide sits beside Windows Explorer and the Settings app; it doesn't replace or modify them. Settings pages still open in Windows' own Settings app.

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

Settings are kept in `%APPDATA%\Glide\config.json`. Before deleting Glide, use **Speed up > Undo everything Glide changed** if you want your old Windows values back.
