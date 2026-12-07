//! Running CLIs: no shell, no console window, stdin input, timeout that kills the whole process tree.
//! Blocking API; the UI calls it on a background thread.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default)]
pub struct RunResult {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    /// Spawn error (not found etc.).
    pub error: Option<String>,
}

pub struct RunOptions<'a> {
    pub input: Option<&'a str>,
    pub cwd: Option<&'a Path>,
    pub env: Vec<(String, String)>,
    pub timeout: Duration,
}

impl Default for RunOptions<'_> {
    fn default() -> Self {
        Self { input: None, cwd: None, env: vec![], timeout: Duration::from_secs(120) }
    }
}

/// A Command that never flashes a console window on Windows.
pub fn command(bin: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

pub fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        let _ = command("taskkill").args(["/pid", &pid.to_string(), "/T", "/F"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
    }
}

pub fn run(bin: &Path, args: &[String], opts: RunOptions) -> RunResult {
    let mut cmd = command(bin);
    cmd.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(cwd) = opts.cwd {
        cmd.current_dir(cwd);
    }
    for (k, v) in &opts.env {
        cmd.env(k, v);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return RunResult { error: Some(e.to_string()), ..Default::default() },
    };
    let input = opts.input.map(str::to_owned);
    let mut stdin = child.stdin.take();
    let writer = std::thread::spawn(move || {
        if let (Some(s), Some(input)) = (stdin.as_mut(), input) {
            let _ = s.write_all(input.as_bytes()); // EPIPE when the CLI exits early
        }
        drop(stdin);
    });
    let read = |mut r: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = r.read_to_end(&mut buf);
            String::from_utf8_lossy(&buf).into_owned()
        })
    };
    let out = read(Box::new(child.stdout.take().expect("piped")));
    let err = read(Box::new(child.stderr.take().expect("piped")));

    let start = Instant::now();
    let mut timed_out = false;
    let code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) if start.elapsed() >= opts.timeout => {
                timed_out = true;
                kill_tree(child.id());
                let _ = child.kill();
                break child.wait().ok().and_then(|s| s.code());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return RunResult { error: Some(e.to_string()), ..Default::default() },
        }
    };
    let _ = writer.join();
    RunResult { code, stdout: out.join().unwrap_or_default(), stderr: err.join().unwrap_or_default(), timed_out, error: None }
}

/// `where <name>` on Windows / `which -a` elsewhere.
pub fn which_all(name: &str) -> Vec<PathBuf> {
    let out = if cfg!(windows) { command("where.exe").arg(name).output() } else { command("which").args(["-a", name]).output() };
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout).lines().map(str::trim).filter(|l| !l.is_empty()).map(PathBuf::from).collect(),
        Err(_) => vec![],
    }
}
