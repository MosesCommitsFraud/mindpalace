//! What the setup window installs with: the NSIS installer it came from, started silently. All file, registry and
//! shortcut work stays in installer/mindpalace.nsi (the same path updates take); this only starts it and follows its
//! progress.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The installer reads these instead of command line options (no quoting rules, see `.onInit` in mindpalace.nsi).
const ENV_PROGRESS: &str = "MINDPALACE_SETUP_PROGRESS";
const ENV_NO_DESKTOP: &str = "MINDPALACE_SETUP_NO_DESKTOP";
const ENV_LANG: &str = "MINDPALACE_SETUP_LANG";
const EXE: &str = "Mindpalace.exe";

/// How the installer started us: `--setup <setup.exe> <install dir> <app guid>`.
#[derive(Clone, Debug)]
pub struct Args {
    /// None = demo (debug builds only): the install is played, nothing is written.
    pub installer: Option<PathBuf>,
    pub dir: PathBuf,
    pub guid: String,
}

/// Some when this process is the setup window.
pub fn args() -> Option<Args> {
    let mut it = std::env::args_os().skip(1);
    if it.next()? != "--setup" {
        return None;
    }
    let installer = it.next().map(PathBuf::from);
    if installer.is_none() && !cfg!(debug_assertions) {
        return None;
    }
    let dir = it.next().map(PathBuf::from).unwrap_or_else(|| dirs::data_local_dir().unwrap_or_default().join("Programs").join("mindpalace"));
    let guid = it.next().map(|g| g.to_string_lossy().into_owned()).unwrap_or_default();
    Some(Args { installer, dir, guid })
}

/// Tells the installer that the window is open; without this file it falls back to its own plain progress page.
pub fn mark_opened() {
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        let _ = std::fs::write(dir.join("ui-opened"), "");
    }
}

/// An installation that is already there.
#[derive(Clone, Debug)]
pub struct Existing {
    pub dir: PathBuf,
    pub version: Option<String>,
}

#[cfg(windows)]
pub fn existing(guid: &str) -> Option<Existing> {
    if guid.is_empty() {
        return None;
    }
    let hkcu = windows_registry::CURRENT_USER;
    let dir = PathBuf::from(hkcu.open(format!("Software\\{guid}")).ok()?.get_string("InstallLocation").ok()?);
    if !dir.join(EXE).is_file() {
        return None;
    }
    let version = hkcu.open(format!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{guid}")).ok().and_then(|k| k.get_string("DisplayVersion").ok());
    Some(Existing { dir, version })
}

#[cfg(not(windows))]
pub fn existing(_: &str) -> Option<Existing> {
    None
}

pub fn has_desktop_shortcut() -> bool {
    dirs::desktop_dir().is_some_and(|d| d.join("Mindpalace.lnk").exists())
}

/// The install folder for a picked one: always a folder of our own, because the uninstaller clears its DLLs. Only an
/// empty or new "Mindpalace" folder, or one that already holds the app, is taken as it is.
pub fn app_folder(picked: &Path) -> PathBuf {
    let named = picked.file_name().is_some_and(|n| n.eq_ignore_ascii_case("mindpalace"));
    let ours = picked.join(EXE).is_file() || std::fs::read_dir(picked).map_or(true, |mut d| d.next().is_none());
    if named && ours { picked.to_path_buf() } else { picked.join("Mindpalace") }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Running,
    Done,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct Progress {
    /// 0..1
    pub frac: f32,
    pub step: &'static str,
    pub outcome: Outcome,
}

/// Where the bar stands when the installer enters a step, and what the window says meanwhile. Unpacking has the
/// long stretch from `FILES` to `FILES_END`, filled by the size of the exe on disk.
const FILES: f32 = 0.12;
const FILES_END: f32 = 0.82;
fn step(key: &str) -> Option<(f32, &'static str)> {
    Some(match key {
        "wait" => (0.04, tr!("Vorbereiten", "Getting ready")),
        "old" => (0.07, tr!("Alte Version entfernen", "Removing the old version")),
        "files" => (FILES, tr!("Dateien entpacken", "Unpacking files")),
        "links" => (0.86, tr!("Verknüpfungen anlegen", "Creating shortcuts")),
        "runtime" => (0.9, tr!("Visual C++ Runtime laden und einrichten", "Downloading and setting up the Visual C++ runtime")),
        "done" => (1., tr!("Abschließen", "Finishing up")),
        _ => return None,
    })
}

pub fn preparing() -> &'static str {
    step("wait").expect("known step").1
}

/// Starts the installation on its own thread; the window polls the returned progress.
pub fn start(args: &Args, dir: PathBuf, desktop: bool) -> Arc<Mutex<Progress>> {
    let state = Arc::new(Mutex::new(Progress { frac: 0.02, step: preparing(), outcome: Outcome::Running }));
    let shared = state.clone();
    let installer = args.installer.clone();
    std::thread::spawn(move || {
        let outcome = match installer {
            Some(setup) => run(&setup, &dir, desktop, &shared).map_or_else(Outcome::Failed, |_| Outcome::Done),
            None => demo(&shared),
        };
        if let Ok(mut p) = shared.lock() {
            if outcome == Outcome::Done {
                p.frac = 1.;
            }
            p.outcome = outcome;
        }
    });
    state
}

fn set(state: &Mutex<Progress>, frac: f32, step: &'static str) {
    if let Ok(mut p) = state.lock() {
        p.frac = p.frac.max(frac);
        p.step = step;
    }
}

/// Fails early, with a sentence the user can act on, when the folder cannot be written to.
fn check_writable(dir: &Path) -> Result<(), String> {
    let probe = dir.join(".mindpalace-setup");
    std::fs::create_dir_all(dir)
        .and_then(|_| std::fs::write(&probe, ""))
        .map_err(|_| tr!("In diesen Ordner darf nicht geschrieben werden. Wähle einen anderen Speicherort.", "You don't have permission to write to this folder. Choose a different location.").to_string())?;
    let _ = std::fs::remove_file(probe);
    Ok(())
}

fn run(setup: &Path, dir: &Path, desktop: bool, state: &Mutex<Progress>) -> Result<(), String> {
    check_writable(dir)?;
    // this process runs the very exe that gets installed
    let own = std::env::current_exe().map_err(|e| e.to_string())?;
    let full = own.metadata().map_err(|e| e.to_string())?.len().max(1);
    let log = own.with_file_name("progress.txt");
    let _ = std::fs::remove_file(&log);

    let mut cmd = std::process::Command::new(setup);
    cmd.env(ENV_PROGRESS, &log).env(ENV_LANG, mindpalace_core::i18n::lang().code());
    if !desktop {
        cmd.env(ENV_NO_DESKTOP, "1");
    }
    // NSIS wants /D= last and without quotes, even with spaces in the path
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        cmd.raw_arg(format!("/S /D={}", dir.display()));
    }
    let mut child = cmd.spawn().map_err(|e| trf!("Der Installer ließ sich nicht starten: {e}", "The installer couldn't be started: {e}"))?;
    let target = dir.join(EXE);
    let status = loop {
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        if let Some((frac, label)) = text.lines().rev().find_map(|l| step(l.trim())) {
            let frac = if frac == FILES {
                let part = target.metadata().map_or(0., |m| m.len() as f32 / full as f32).min(1.);
                FILES + (FILES_END - FILES) * part
            } else {
                frac
            };
            set(state, frac, label);
        }
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            break st;
        }
        std::thread::sleep(Duration::from_millis(40));
    };
    match status.code() {
        Some(0) if target.metadata().is_ok_and(|m| m.len() == full) => Ok(()),
        Some(2) => Err(still_running()),
        code => Err(trf!("Die Installation wurde nicht abgeschlossen (Code {}).", "The installation didn't finish (code {}).", code.unwrap_or(-1))),
    }
}

fn still_running() -> String {
    tr!("Mindpalace läuft noch. Schließe die App und versuche es erneut.", "Mindpalace is still running. Close the app and try again.").into()
}

/// Plays an installation for design work (`mindpalace --setup`); `MINDPALACE_DEBUG_SETUP=fail` ends in the error.
fn demo(state: &Mutex<Progress>) -> Outcome {
    for (key, ms) in [("wait", 400), ("old", 500), ("files", 2400), ("links", 500), ("done", 0)] {
        let Some((frac, label)) = step(key) else { continue };
        for i in 0..20 {
            let k = if key == "files" { (FILES_END - FILES) * i as f32 / 20. } else { 0. };
            set(state, frac + k, label);
            std::thread::sleep(Duration::from_millis(ms / 20));
        }
        if key == "files" && std::env::var("MINDPALACE_DEBUG_SETUP").as_deref() == Ok("fail") {
            return Outcome::Failed(still_running());
        }
    }
    Outcome::Done
}

/// Starts the installed app, independent of this process and its temporary folder.
pub fn launch(dir: &Path) -> std::io::Result<()> {
    std::process::Command::new(dir.join(EXE)).current_dir(dir).spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installs_into_a_folder_of_its_own() {
        let root = std::env::temp_dir().join(format!("mp-setup-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let own = root.join("mindpalace");
        std::fs::create_dir_all(&own).unwrap();
        assert_eq!(app_folder(&root), root.join("Mindpalace"));
        assert_eq!(app_folder(&own), own, "empty folder of that name");
        std::fs::write(own.join("foreign.dll"), "").unwrap();
        assert_eq!(app_folder(&own), own.join("Mindpalace"), "somebody else's files");
        std::fs::write(own.join(EXE), "").unwrap();
        assert_eq!(app_folder(&own), own, "an existing install");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn steps_move_forward() {
        let f: Vec<f32> = ["wait", "old", "files", "links", "runtime", "done"].iter().map(|s| step(s).unwrap().0).collect();
        assert!(f.windows(2).all(|w| w[0] < w[1]) && FILES_END < f[3]);
    }
}
