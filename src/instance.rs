//! One window: later launches hand their folder to the Glide already open.
use crate::{config::Config, workers::{Msg, Tx}};
use std::{fs, path::PathBuf, time::Duration};

fn dir() -> PathBuf { Config::file().with_file_name("inbox") }

/// `Some(lock)` if this is the first Glide. Keep the file alive while running.
/// `patient`: this copy replaces one that is just closing, so wait for it.
pub fn claim(patient: bool, name: &str) -> Option<fs::File> {
    let _ = fs::create_dir_all(dir());
    let f = fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir().with_file_name(name)).ok()?;
    // A restarting Glide needs a moment to let go.
    for _ in 0..if patient { 125 } else { 1 } {
        if f.try_lock().is_ok() { return Some(f); }
        if patient { std::thread::sleep(Duration::from_millis(40)); }
    }
    None
}

/// Ask the running Glide to show `folder` (or just come to the front).
pub fn hand_over(folder: Option<&PathBuf>, page: &str) -> bool {
    crate::winsys::allow_focus();
    let id = format!("{}-{}", std::process::id(), chrono::Local::now().timestamp_micros());
    let tmp = dir().join(format!("{id}.tmp"));
    let text = format!("{page}\n{}", folder.map(|p| p.display().to_string()).unwrap_or_default());
    let ask = dir().join(format!("{id}.open"));
    if fs::write(&tmp, text).and_then(|_| fs::rename(&tmp, &ask)).is_err() { return false; }
    // Only leave if the other copy really took it; it may be stuck.
    for _ in 0..200 {
        std::thread::sleep(Duration::from_millis(15));
        if !ask.exists() { return true; }
    }
    let _ = fs::remove_file(ask);
    false
}

/// Which version is waiting in the background.
fn version_file() -> PathBuf { dir().with_file_name("running") }
pub fn older_running() -> bool { fs::read_to_string(version_file()).is_ok_and(|v| crate::shell::older(&v, env!("CARGO_PKG_VERSION"))) }

pub fn listen(tx: Tx) {
    let _ = fs::write(version_file(), env!("CARGO_PKG_VERSION"));
    // Requests from before this start are stale.
    for e in fs::read_dir(dir()).into_iter().flatten().flatten() { let _ = fs::remove_file(e.path()); }
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(40));
        for e in fs::read_dir(dir()).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().is_none_or(|x| x != "open") { continue; }
            let text = fs::read_to_string(&p).unwrap_or_default();
            let _ = fs::remove_file(&p);
            let (page, folder) = text.split_once('\n').unwrap_or((&text, ""));
            // A newer Glide wants to take over.
            if page == "quit" { std::process::exit(0); }
            crate::shell::show();
            tx.send(Msg::OpenRequest { page: page.into(), folder: Some(folder).filter(|f| !f.is_empty()).map(PathBuf::from), select: vec![] });
        }
    });
}
