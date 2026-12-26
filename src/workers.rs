//! Background threads. The UI thread never waits on a disk.
use crate::{files::{self, Drive, Entry}, index::Index};
use eframe::egui::{ColorImage, Context};
use std::{collections::HashMap, io::Read, path::{Path, PathBuf}, sync::{mpsc::Sender, Arc, Condvar, Mutex}, time::{Duration, SystemTime}};

pub enum Msg {
    Listed { tab: u64, gen: u64, res: Result<Vec<Entry>, String> },
    Found { tab: u64, gen: u64, res: Vec<Entry> },
    Changed(PathBuf),
    Drives(Vec<Drive>),
    Done { res: Result<String, String>, select: Vec<PathBuf> },
    Thumb(PathBuf, Option<(ColorImage, [u32; 2])>),
    Text(PathBuf, Option<String>),
    IndexReady,
    #[cfg_attr(not(windows), allow(dead_code))]
    Summon,
    #[cfg_attr(not(windows), allow(dead_code))]
    HotkeyTaken,
    Apps(Vec<(String, PathBuf)>),
    OpenRequest { page: String, folder: Option<PathBuf>, select: Vec<PathBuf> },
    Panel(crate::panels::Data),
    Bench(Vec<crate::bench::Row>),
}

#[derive(Clone)]
pub struct Tx { pub tx: Sender<Msg>, pub ctx: Context }
impl Tx {
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        self.ctx.request_repaint();
    }
    pub fn spawn(&self, f: impl FnOnce() -> Msg + Send + 'static) {
        let me = self.clone();
        std::thread::spawn(move || me.send(f()));
    }
}

/// Runs only the newest request per tab, so fast typing never queues up.
type Requests = HashMap<u64, (u64, String, Arc<Index>)>;
#[derive(Clone)]
pub struct Searcher(Arc<(Mutex<Requests>, Condvar)>);
impl Searcher {
    pub fn start(tx: Tx) -> Self {
        let s = Searcher(Default::default());
        let me = s.clone();
        std::thread::spawn(move || loop {
            let (tab, (gen, q, ix)) = {
                let mut m = me.0.0.lock().unwrap();
                loop {
                    if let Some(k) = m.keys().next().copied() { break (k, m.remove(&k).unwrap()); }
                    m = me.0.1.wait(m).unwrap();
                }
            };
            tx.send(Msg::Found { tab, gen, res: ix.search(&q, 400) });
        });
        s
    }
    pub fn ask(&self, tab: u64, gen: u64, q: String, ix: Arc<Index>) {
        self.0.0.lock().unwrap().insert(tab, (gen, q, ix));
        self.0.1.notify_one();
    }
}

/// Image previews, newest request first.
#[derive(Clone)]
pub struct Thumbs(Arc<(Mutex<Vec<PathBuf>>, Condvar)>);
impl Thumbs {
    pub fn start(tx: Tx) -> Self {
        let s = Thumbs(Default::default());
        for _ in 0..3 {
            let (me, tx) = (s.clone(), tx.clone());
            std::thread::spawn(move || loop {
                let p = {
                    let mut q = me.0.0.lock().unwrap();
                    loop {
                        if let Some(p) = q.pop() { break p; }
                        q = me.0.1.wait(q).unwrap();
                    }
                };
                // Damaged pictures can crash a decoder.
                let img = std::panic::catch_unwind(|| thumb(&p)).ok().flatten();
                tx.send(Msg::Thumb(p, img));
            });
        }
        s
    }
    pub fn ask(&self, p: PathBuf) { self.0.0.lock().unwrap().push(p); self.0.1.notify_one(); }
    pub fn clear(&self) { self.0.0.lock().unwrap().clear(); }
}

fn thumb(p: &Path) -> Option<(ColorImage, [u32; 2])> {
    use image::{ImageDecoder, ImageReader, Limits};
    if std::fs::metadata(p).ok()?.len() > 80 << 20 { return None; }
    let mut r = ImageReader::open(p).ok()?.with_guessed_format().ok()?;
    let mut lim = Limits::default();
    lim.max_alloc = Some(400 << 20);
    r.limits(lim);
    let mut d = r.into_decoder().ok()?;
    let turn = d.orientation().ok();
    let mut img = image::DynamicImage::from_decoder(d).ok()?;
    if let Some(o) = turn { img.apply_orientation(o); }
    let size = [img.width(), img.height()];
    if size[0] > 420 || size[1] > 420 { img = img.thumbnail(420, 420); }
    let rgba = img.to_rgba8();
    Some((ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba), size))
}

pub fn has_thumb(ext: &str) -> bool { matches!(ext, "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp") }

pub fn read_text(p: &Path) -> Option<String> {
    let mut b = vec![];
    std::fs::File::open(p).ok()?.take(6000).read_to_end(&mut b).ok()?;
    if b.contains(&0) { return None; }
    Some(String::from_utf8_lossy(&b).trim_end_matches('\u{fffd}').replace('\t', "    "))
}

/// Notices files being added or removed in the open folder.
#[derive(Clone, Default)]
pub struct Watch(Arc<Mutex<Option<(PathBuf, Option<SystemTime>)>>>);
impl Watch {
    pub fn start(tx: Tx) -> Self {
        let w = Watch::default();
        let me = w.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(1000));
            let cur = me.0.lock().unwrap().clone();
            let Some((p, old)) = cur else { continue };
            let now = mtime(&p);
            if now != old {
                let mut g = me.0.lock().unwrap();
                if g.as_ref().is_some_and(|(q, _)| *q == p) {
                    *g = Some((p.clone(), now));
                    drop(g);
                    if old.is_some() { tx.send(Msg::Changed(p)); }
                }
            }
        });
        w
    }
    pub fn set(&self, p: &Path) {
        let mut g = self.0.lock().unwrap();
        if g.as_ref().is_none_or(|(q, _)| q != p) { *g = Some((p.to_path_buf(), None)); }
    }
}
fn mtime(p: &Path) -> Option<SystemTime> { std::fs::metadata(p).ok()?.modified().ok() }

pub fn refresh_drives(tx: &Tx) { tx.spawn(|| Msg::Drives(files::drives())); }
