//! In-memory filename index: walk folders once in the background, then every
//! search is a scan over one contiguous string.
use crate::files::Entry;
use std::{collections::HashSet, fs, path::PathBuf, sync::{atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed}, Arc, Condvar, Mutex, RwLock}};

const MAX_ITEMS: usize = 3_000_000;
const WALKERS: usize = 4;

struct Item { dir: u32, name: u32, lower: u32, name_len: u16, lower_len: u16, is_dir: bool }

#[derive(Default)]
struct Data { dirs: Vec<PathBuf>, names: String, lower: String, items: Vec<Item> }

#[derive(Default)]
pub struct Index { data: RwLock<Data>, pub count: AtomicUsize, pub done: AtomicBool, cancel: AtomicBool }

struct Queue { dirs: Vec<PathBuf>, active: usize }

impl Index {
    pub fn build(roots: Vec<PathBuf>, skip: Vec<String>, on_done: impl Fn() + Send + Sync + 'static) -> Arc<Index> {
        let ix = Arc::new(Index::default());
        let skip: Arc<HashSet<String>> = Arc::new(skip.iter().map(|s| s.to_lowercase()).collect());
        // Drop roots inside other roots so nothing is listed twice.
        let mut tops: Vec<PathBuf> = vec![];
        let mut sorted = roots;
        sorted.sort();
        for r in sorted {
            if !tops.iter().any(|t| r.starts_with(t)) { tops.push(r); }
        }
        let queue = Arc::new((Mutex::new(Queue { dirs: tops, active: 0 }), Condvar::new()));
        let on_done = Arc::new(on_done);
        let left = Arc::new(AtomicUsize::new(WALKERS));
        for _ in 0..WALKERS {
            let (ix, skip, queue, on_done, left) = (ix.clone(), skip.clone(), queue.clone(), on_done.clone(), left.clone());
            std::thread::spawn(move || {
                ix.walk(&skip, &queue);
                if left.fetch_sub(1, Relaxed) == 1 {
                    ix.done.store(true, Relaxed);
                    on_done();
                }
            });
        }
        ix
    }

    pub fn cancel(&self) { self.cancel.store(true, Relaxed); }

    fn walk(&self, skip: &HashSet<String>, (queue, wake): &(Mutex<Queue>, Condvar)) {
        loop {
            let dir = {
                let mut q = queue.lock().unwrap();
                loop {
                    if self.cancel.load(Relaxed) || self.count.load(Relaxed) >= MAX_ITEMS {
                        q.dirs.clear();
                    }
                    if let Some(d) = q.dirs.pop() { q.active += 1; break d; }
                    if q.active == 0 { wake.notify_all(); return; }
                    q = wake.wait(q).unwrap();
                }
            };
            let mut found = vec![];
            let mut sub = vec![];
            if let Ok(rd) = fs::read_dir(&dir) {
                for e in rd.flatten() {
                    // Links are listed but never followed, so loops are impossible.
                    let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
                    let name = e.file_name().to_string_lossy().into_owned();
                    let lower = name.to_lowercase();
                    if is_dir && skip.contains(&lower) { continue; }
                    if is_dir { sub.push(e.path()); }
                    found.push((name, lower, is_dir));
                }
            }
            if !found.is_empty() {
                let mut d = self.data.write().unwrap();
                let di = d.dirs.len() as u32;
                d.dirs.push(dir);
                for (name, lower, is_dir) in &found {
                    let item = Item {
                        dir: di, name: d.names.len() as u32, lower: d.lower.len() as u32,
                        name_len: name.len() as u16, lower_len: lower.len() as u16, is_dir: *is_dir,
                    };
                    d.names.push_str(name);
                    d.lower.push_str(lower);
                    d.items.push(item);
                }
                self.count.fetch_add(found.len(), Relaxed);
            }
            let mut q = queue.lock().unwrap();
            q.dirs.append(&mut sub);
            q.active -= 1;
            wake.notify_all();
        }
    }

    /// Best matches first. Results that no longer exist on disk are dropped.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Entry> {
        let q = Query::new(query);
        if q.is_empty() { return vec![]; }
        let paths: Vec<PathBuf> = {
            let d = self.data.read().unwrap();
            let mut hits: Vec<(i32, u32)> = d.items.iter().enumerate().filter_map(|(i, it)| {
                let l = &d.lower[it.lower as usize..it.lower as usize + it.lower_len as usize];
                q.score(l, it.is_dir).map(|s| (-s, i as u32))
            }).collect();
            let keep = limit * 2;
            if hits.len() > keep {
                hits.select_nth_unstable(keep);
                hits.truncate(keep);
            }
            hits.sort_unstable();
            hits.iter().map(|(_, i)| {
                let it = &d.items[*i as usize];
                d.dirs[it.dir as usize].join(&d.names[it.name as usize..it.name as usize + it.name_len as usize])
            }).collect()
        };
        paths.into_iter().filter_map(|p| Entry::from_path(p).ok()).take(limit).collect()
    }
}

/// All words must appear; `ext:pdf` limits the file type.
pub struct Query { terms: Vec<String>, ext: Option<String> }

impl Query {
    pub fn new(q: &str) -> Query {
        let mut out = Query { terms: vec![], ext: None };
        for t in q.to_lowercase().split_whitespace() {
            match t.strip_prefix("ext:") {
                Some(e) => out.ext = Some(format!(".{}", e.trim_start_matches('.'))).filter(|e| e.len() > 1),
                None => out.terms.push(t.to_string()),
            }
        }
        out
    }
    pub fn is_empty(&self) -> bool { self.terms.is_empty() && self.ext.is_none() }

    pub fn score(&self, lower: &str, is_dir: bool) -> Option<i32> {
        if let Some(e) = &self.ext {
            if is_dir || !lower.ends_with(e.as_str()) { return None; }
        }
        let mut total = 0;
        for t in &self.terms {
            let at = lower.find(t.as_str())?;
            let rest = &lower[at + t.len()..];
            total += if at == 0 && (rest.is_empty() || rest.starts_with('.')) { 1000 }
                else if at == 0 { 700 }
                else if !lower[..at].ends_with(char::is_alphanumeric) { 500 }
                else { 300 };
        }
        Some(total - lower.len().min(200) as i32 + if is_dir { 20 } else { 0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranking() {
        let q = Query::new("report");
        let s = |n| q.score(n, false);
        assert!(s("report.pdf") > s("reports-old.pdf"));
        assert!(s("reports-old.pdf") > s("my report.pdf"));
        assert!(s("my report.pdf") > s("xreportx.pdf"));
        assert_eq!(s("other"), None);
        let q = Query::new("tax ext:pdf 2024");
        assert!(q.score("2024 tax.pdf", false).is_some());
        assert!(q.score("2024 tax.doc", false).is_none());
    }
    #[test]
    fn builds_and_finds() {
        let root = std::env::temp_dir().join(format!("glide-ix-{}", std::process::id()));
        for i in 0..20 {
            fs::create_dir_all(root.join(format!("d{i}/sub"))).unwrap();
            fs::write(root.join(format!("d{i}/sub/Note {i}.txt")), "").unwrap();
        }
        fs::create_dir_all(root.join("node_modules")).unwrap();
        fs::write(root.join("node_modules/Note 7.txt"), "").unwrap();
        let ix = Index::build(vec![root.clone(), root.join("d1")], vec!["node_modules".into()], || {});
        while !ix.done.load(Relaxed) { std::thread::sleep(std::time::Duration::from_millis(5)); }
        assert_eq!(ix.count.load(Relaxed), 60);
        let r = ix.search("note 7", 10);
        assert_eq!(r.iter().filter(|e| e.name == "Note 7.txt").count(), 1);
        fs::remove_file(&r[0].path).unwrap();
        assert!(ix.search("note 7", 10).iter().all(|e| e.name != "Note 7.txt"));
        fs::remove_dir_all(root).unwrap();
    }
}
