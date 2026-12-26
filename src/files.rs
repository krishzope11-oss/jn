//! Folder listing, sorting and file operations. Nothing here touches the UI.
use crate::config::SortBy;
use std::{cmp::Ordering, fs, io, path::{Path, PathBuf}, time::SystemTime};

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub lower: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub hidden: bool,
}

impl Entry {
    pub fn new(path: PathBuf, name: String, meta: Option<&fs::Metadata>) -> Entry {
        Entry {
            lower: name.to_lowercase(),
            is_dir: meta.is_some_and(|m| m.is_dir()),
            size: meta.map_or(0, |m| m.len()),
            modified: meta.and_then(|m| m.modified().ok()),
            hidden: is_hidden(&name, meta),
            name,
            path,
        }
    }
    pub fn from_path(path: PathBuf) -> io::Result<Entry> {
        let m = fs::metadata(&path)?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Entry::new(path, name, Some(&m)))
    }
    pub fn ext(&self) -> &str {
        if self.is_dir { return ""; }
        match self.lower.rfind('.') { Some(i) if i > 0 => &self.lower[i + 1..], _ => "" }
    }
    pub fn kind(&self) -> Kind {
        if self.is_dir { Kind::Folder } else { Kind::of(self.ext()) }
    }
}

#[cfg(windows)]
fn is_hidden(_: &str, m: Option<&fs::Metadata>) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.is_some_and(|m| m.file_attributes() & 0x2 != 0)
}
#[cfg(not(windows))]
fn is_hidden(name: &str, _: Option<&fs::Metadata>) -> bool {
    name.starts_with('.')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind { Folder, Image, Video, Audio, Document, Sheet, Slides, Code, Archive, App, Other }

impl Kind {
    pub fn of(ext: &str) -> Kind {
        match ext {
            "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" | "ico" | "heic" | "tif" | "tiff" | "psd" | "avif" => Kind::Image,
            "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "m4v" => Kind::Video,
            "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "opus" | "wma" => Kind::Audio,
            "pdf" | "doc" | "docx" | "txt" | "md" | "rtf" | "odt" | "epub" | "log" => Kind::Document,
            "xls" | "xlsx" | "csv" | "ods" | "tsv" => Kind::Sheet,
            "ppt" | "pptx" | "odp" => Kind::Slides,
            "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "cpp" | "h" | "cs" | "java" | "go" | "html" | "css" | "json"
            | "toml" | "yaml" | "yml" | "xml" | "sh" | "ps1" | "bat" | "cmd" | "sql" | "lua" | "php" | "rb" | "ini" | "cfg" => Kind::Code,
            "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "iso" | "cab" => Kind::Archive,
            "exe" | "msi" | "lnk" | "appx" | "msix" | "dll" => Kind::App,
            _ => Kind::Other,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Kind::Folder => "Folder", Kind::Image => "Image", Kind::Video => "Video", Kind::Audio => "Audio",
            Kind::Document => "Document", Kind::Sheet => "Spreadsheet", Kind::Slides => "Slides", Kind::Code => "Code",
            Kind::Archive => "Archive", Kind::App => "App", Kind::Other => "File",
        }
    }
}

/// On Windows `DirEntry::metadata` is already in the directory listing, so
/// this makes one pass over the folder and no extra call per file.
pub fn list(dir: &Path) -> io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir)?.flatten() {
        let mut meta = e.metadata().ok();
        // Hidden is about the link itself, not the folder it leads to.
        let hidden = is_hidden(&e.file_name().to_string_lossy(), meta.as_ref());
        if meta.as_ref().is_some_and(|m| m.file_type().is_symlink()) {
            meta = fs::metadata(e.path()).ok().or(meta);
        }
        out.push(Entry { hidden, ..Entry::new(e.path(), e.file_name().to_string_lossy().into_owned(), meta.as_ref()) });
    }
    Ok(out)
}

/// "file2" sorts before "file10".
pub fn natural(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let run = |s: &[u8], mut k: usize| {
                while k < s.len() && s[k] == b'0' { k += 1; }
                let start = k;
                while k < s.len() && s[k].is_ascii_digit() { k += 1; }
                (start, k)
            };
            let ((s, e), (t, f)) = (run(a, i), run(b, j));
            let o = (e - s).cmp(&(f - t)).then_with(|| a[s..e].cmp(&b[t..f]));
            if o != Ordering::Equal { return o; }
            (i, j) = (e, f);
        } else {
            if a[i] != b[j] { return a[i].cmp(&b[j]); }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j)).then_with(|| a.cmp(b))
}

pub fn sort(v: &mut [Entry], by: SortBy, desc: bool, folders_first: bool) {
    v.sort_unstable_by(|a, b| {
        let group = if folders_first { b.is_dir.cmp(&a.is_dir) } else { Ordering::Equal };
        let o = match by {
            SortBy::Name => Ordering::Equal,
            SortBy::Modified => a.modified.cmp(&b.modified),
            SortBy::Kind => a.kind().cmp(&b.kind()).then_with(|| a.ext().cmp(b.ext())),
            SortBy::Size => a.size.cmp(&b.size),
        }
        .then_with(|| natural(&a.lower, &b.lower));
        group.then(if desc { o.reverse() } else { o })
    });
}

pub fn human(n: u64) -> String {
    let mut f = n as f64;
    for u in ["B", "KB", "MB", "GB"] {
        if f < 1024.0 {
            return if u == "B" || f >= 100.0 { format!("{f:.0} {u}") } else { format!("{f:.1} {u}") };
        }
        f /= 1024.0;
    }
    format!("{f:.1} TB")
}

/// First free name: "a.txt", "a (2).txt", "a (3).txt" ...
pub fn free_name(dir: &Path, name: &str, is_dir: bool) -> PathBuf {
    let first = dir.join(name);
    if fs::symlink_metadata(&first).is_err() { return first; }
    let (stem, ext) = match name.rfind('.') { Some(i) if i > 0 && !is_dir => name.split_at(i), _ => (name, "") };
    (2..).map(|n| dir.join(format!("{stem} ({n}){ext}"))).find(|p| fs::symlink_metadata(p).is_err()).unwrap()
}

pub fn check_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() || name == "." || name == ".." { return Err("Type a name first".into()); }
    if name.chars().any(|c| "\\/:*?\"<>|".contains(c) || c.is_control()) {
        return Err("Names can't contain \\ / : * ? \" < > |".into());
    }
    if name.ends_with(['.', ' ']) { return Err("Names can't end with a dot or a space".into()); }
    Ok(())
}

pub fn rename(from: &Path, name: &str) -> Result<PathBuf, String> {
    check_name(name)?;
    let to = from.with_file_name(name);
    if to == from { return Ok(to); }
    // A case-only rename finds "itself" on Windows, which is fine.
    let same = from.to_string_lossy().to_lowercase() == to.to_string_lossy().to_lowercase() && cfg!(windows);
    if !same && fs::symlink_metadata(&to).is_ok() { return Err(format!("\"{name}\" already exists")); }
    fs::rename(from, &to).map_err(|e| e.to_string())?;
    Ok(to)
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(from)?;
    if m.file_type().is_symlink() {
        // Refusing (instead of skipping) also keeps a move from deleting its source.
        return Err(io::Error::other(format!("{} is a link; links aren't copied", from.display())));
    }
    if m.is_dir() {
        fs::create_dir(to)?;
        for e in fs::read_dir(from)? {
            let e = e?;
            copy_tree(&e.path(), &to.join(e.file_name()))?;
        }
        Ok(())
    } else {
        fs::copy(from, to).map(|_| ())
    }
}

/// Copy or move into `dir`. Never overwrites; clashes get a numbered name.
pub fn transfer(src: &Path, dir: &Path, cut: bool) -> Result<PathBuf, String> {
    let name = src.file_name().ok_or("Can't copy a whole drive")?.to_string_lossy().into_owned();
    let meta = fs::symlink_metadata(src).map_err(|e| format!("{name}: {e}"))?;
    let real_dir = fs::canonicalize(dir).map_err(|e| e.to_string())?;
    if meta.is_dir() {
        let real_src = fs::canonicalize(src).map_err(|e| e.to_string())?;
        if real_dir.starts_with(&real_src) { return Err(format!("Can't put \"{name}\" inside itself")); }
    }
    if cut && src.parent().and_then(|p| fs::canonicalize(p).ok()).is_some_and(|p| p == real_dir) {
        return Ok(src.to_path_buf());
    }
    let to = free_name(dir, &name, meta.is_dir());
    if cut && fs::rename(src, &to).is_ok() { return Ok(to); }
    copy_tree(src, &to).map_err(|e| format!("{name}: {e} (a partial copy may remain)"))?;
    if cut {
        let gone = if meta.is_dir() { fs::remove_dir_all(src) } else { fs::remove_file(src) };
        gone.map_err(|e| format!("Copied \"{name}\" but couldn't remove the original: {e}"))?;
    }
    Ok(to)
}

#[derive(Clone, Debug)]
pub struct Drive { pub path: PathBuf, pub label: String, pub total: u64, pub free: u64 }

#[cfg(windows)]
pub fn drives() -> Vec<Drive> {
    use windows_sys::Win32::Storage::FileSystem::*;
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8).filter(|i| mask & (1 << i) != 0).map(|i| {
        let letter = (b'A' + i) as char;
        let root = format!("{letter}:\\");
        let w: Vec<u16> = root.encode_utf16().chain([0]).collect();
        let (mut free, mut total, mut name) = (0u64, 0u64, [0u16; 64]);
        unsafe {
            GetDiskFreeSpaceExW(w.as_ptr(), &mut free, &mut total, std::ptr::null_mut());
            GetVolumeInformationW(w.as_ptr(), name.as_mut_ptr(), 64, std::ptr::null_mut(), std::ptr::null_mut(),
                std::ptr::null_mut(), std::ptr::null_mut(), 0);
        }
        let end = name.iter().position(|c| *c == 0).unwrap_or(0);
        let vol = String::from_utf16_lossy(&name[..end]);
        let label = if vol.is_empty() { format!("Drive ({letter}:)") } else { format!("{vol} ({letter}:)") };
        Drive { path: root.into(), label, total, free }
    }).collect()
}
#[cfg(not(windows))]
pub fn drives() -> Vec<Drive> {
    vec![Drive { path: "/".into(), label: "Root".into(), total: 0, free: 0 }]
}

/// Windows asks first if something is too big for the Recycle Bin.
#[cfg(windows)]
pub fn recycle(paths: &[PathBuf]) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::*;
    // A list of zero-terminated paths, with an extra zero at the end.
    let from: Vec<u16> = paths.iter().flat_map(|p| p.as_os_str().encode_wide().chain([0])).chain([0]).collect();
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING) as u16;
    let code = unsafe { SHFileOperationW(&mut op) };
    let stopped = op.fAnyOperationsAborted != 0;
    if code == 0 && !stopped { return Ok(()); }
    let left = paths.iter().filter(|p| fs::symlink_metadata(p).is_ok()).count();
    Err(if stopped || code == 1223 { format!("Delete cancelled, {left} left") } else { format!("{left} couldn't be deleted. A file may be open in another app, or its path too long (code {code})") })
}
#[cfg(not(windows))]
pub fn recycle(paths: &[PathBuf]) -> Result<(), String> { trash::delete_all(paths).map_err(|e| e.to_string()) }

#[cfg(test)]
mod tests {
    use super::*;
    struct Tmp(PathBuf);
    impl Tmp {
        fn new(n: &str) -> Tmp {
            let p = std::env::temp_dir().join(format!("glide-{n}-{}", std::process::id()));
            fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
    }
    impl Drop for Tmp { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }

    #[test]
    fn natural_order() {
        let mut v = vec!["file10", "file2", "file1", "file02", "a", "file"];
        v.sort_by(|a, b| natural(a, b));
        assert_eq!(v, ["a", "file", "file1", "file02", "file2", "file10"]);
    }
    #[test]
    fn copy_never_overwrites() {
        let t = Tmp::new("copy");
        fs::write(t.0.join("a.txt"), "one").unwrap();
        let p = transfer(&t.0.join("a.txt"), &t.0, false).unwrap();
        assert_eq!(p.file_name().unwrap(), "a (2).txt");
        fs::create_dir(t.0.join("d")).unwrap();
        fs::write(t.0.join("d/a.txt"), "two").unwrap();
        let p = transfer(&t.0.join("a.txt"), &t.0.join("d"), true).unwrap();
        assert_eq!(fs::read_to_string(p).unwrap(), "one");
        assert_eq!(fs::read_to_string(t.0.join("d/a.txt")).unwrap(), "two");
        assert!(!t.0.join("a.txt").exists());
    }
    #[test]
    fn refuses_folder_into_itself() {
        let t = Tmp::new("self");
        fs::create_dir_all(t.0.join("d/e")).unwrap();
        assert!(transfer(&t.0.join("d"), &t.0.join("d/e"), true).is_err());
        assert!(transfer(&t.0.join("d"), &t.0.join("d"), false).is_err());
        assert!(t.0.join("d/e").exists());
        // Moving to where it already is changes nothing.
        assert_eq!(transfer(&t.0.join("d"), &t.0, true).unwrap(), t.0.join("d"));
    }
    #[test]
    fn rename_rules() {
        let t = Tmp::new("ren");
        fs::write(t.0.join("a"), "").unwrap();
        fs::write(t.0.join("b"), "").unwrap();
        assert!(rename(&t.0.join("a"), "b").is_err());
        assert!(rename(&t.0.join("a"), "..").is_err());
        assert!(rename(&t.0.join("a"), "x/y").is_err());
        rename(&t.0.join("a"), "A2").unwrap();
        assert!(t.0.join("A2").exists());
    }
    #[test]
    fn lists_and_sorts() {
        let t = Tmp::new("list");
        fs::create_dir(t.0.join("z")).unwrap();
        fs::write(t.0.join("b.txt"), "12345").unwrap();
        fs::write(t.0.join("a.png"), "1").unwrap();
        let mut v = list(&t.0).unwrap();
        let names = |v: &[Entry]| v.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
        sort(&mut v, SortBy::Name, false, true);
        assert_eq!(names(&v), ["z", "a.png", "b.txt"]);
        sort(&mut v, SortBy::Size, true, true);
        assert_eq!(names(&v), ["z", "b.txt", "a.png"]);
        assert_eq!(v[2].kind(), Kind::Image);
    }
    /// Timing check: cargo test --release -- --ignored --nocapture speed
    #[test]
    #[ignore]
    fn speed() {
        use crate::index::Index;
        use std::time::Instant;
        let t = Tmp::new("speed");
        for i in 0..20_000 { fs::write(t.0.join(format!("photo {i}.jpg")), "").unwrap(); }
        let s = Instant::now();
        let mut v = list(&t.0).unwrap();
        sort(&mut v, SortBy::Name, false, true);
        println!("list and sort {} files: {:?}", v.len(), s.elapsed());
        let s = Instant::now();
        let ix = Index::build(vec![t.0.clone(), "/usr".into()], vec![], || {});
        while !ix.done.load(std::sync::atomic::Ordering::Relaxed) { std::thread::sleep(std::time::Duration::from_millis(2)); }
        println!("index {} files: {:?}", ix.count.load(std::sync::atomic::Ordering::Relaxed), s.elapsed());
        let s = Instant::now();
        let n = ix.search("photo 199", 400).len();
        println!("search, {n} results: {:?}", s.elapsed());
    }
    /// The old compatibility links in the user's folder must stay out of sight.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn hidden_links_are_hidden() {
        let all = list(&dirs::home_dir().unwrap()).unwrap();
        assert!(all.iter().find(|e| e.name == "Application Data").unwrap().hidden);
    }
}
