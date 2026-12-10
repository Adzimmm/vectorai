//! AiClient's launcher for VectorAI on Windows: what `adzim/app-launcher.zsh` does on the Mac.
//!
//! Installed as `<App>\VectorAI (Client).exe` beside the engine (`vectorcraft.exe`), `adzim\` (the brain
//! `kraf_otak.py`, `build.json`, `vectorcraft-cli.exe`) and `tools\` (uv.exe, ffmpeg.exe; Claude Code is installed by the panel's first sign-in). It:
//! 1. reads `adzim\build.json`: `app_name`, `port`, `engine`;
//! 2. keeps the engine's settings in `%APPDATA%\<app_name>` and Adzim's chat in its `adzim\`, and starts the chat empty;
//! 3. opens the engine's control channel on `port` with a fresh token (64 hex), which Adzim's MCP server uses;
//! 4. puts `tools\` first on PATH, starts the app and waits. The Adzim panel starts the brain itself (through
//!    `tools\uv.exe`) and writes its pid to `adzim\brain.pid`; when the app quits, that brain is ended too.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// CREATE_NO_WINDOW: console programs (taskkill, tasklist, powershell) run without a window.
#[cfg(windows)]
fn no_window(c: &mut Command) -> &mut Command {
    use std::os::windows::process::CommandExt;
    c.creation_flags(0x0800_0000)
}
#[cfg(not(windows))]
fn no_window(c: &mut Command) -> &mut Command {
    c
}

/// A string field of a flat JSON object (build.json is written by our own scripts: no escapes in these values).
fn field(json: &str, key: &str) -> Option<String> {
    let at = json.find(&format!("\"{key}\""))? + key.len() + 2;
    let rest = json[at..].trim_start().strip_prefix(':')?.trim_start();
    if let Some(s) = rest.strip_prefix('"') {
        return s.find('"').map(|e| s[..e].to_string());
    }
    let end = rest.find([',', '}']).unwrap_or(rest.len());
    Some(rest[..end].trim().to_string())
}

/// 64 hex digits from the OS's randomness (std's RandomState keys come from it).
fn token() -> String {
    (0..4)
        .map(|i| {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u64(i);
            h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
            format!("{:016x}", h.finish())
        })
        .collect()
}

/// A message box without any extra crate: PowerShell's.
fn alert(title: &str, text: &str) {
    let ps = format!(
        "Add-Type -AssemblyName PresentationFramework; [System.Windows.MessageBox]::Show('{}', '{}') | Out-Null",
        text.replace('\'', "''"),
        title.replace('\'', "''")
    );
    let _ = no_window(Command::new("powershell.exe").args(["-NoProfile", "-Command", &ps])).status();
}

fn log_file(p: &Path) -> Stdio {
    std::fs::OpenOptions::new().create(true).append(true).open(p).map_or_else(|_| Stdio::null(), Stdio::from)
}

/// Ends this app's brain (the pid the panel wrote), with everything it started (uv → python → claude). Only when that
/// pid is still a uv or python process: a pid left from a crash may belong to something else by now.
fn end_brain(dir: &Path) {
    let pid_file = dir.join("brain.pid");
    let Some(pid) = std::fs::read_to_string(&pid_file).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())) else {
        return;
    };
    let image = no_window(Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"]).stdin(Stdio::null()).stderr(Stdio::null()))
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase())
        .unwrap_or_default();
    if image.contains("\"uv.exe\"") || image.contains("\"python") {
        let _ = no_window(Command::new("taskkill").args(["/F", "/T", "/PID", &pid]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())).status();
    }
    let _ = std::fs::remove_file(pid_file);
}

fn main() {
    let exe = std::env::current_exe().expect("own path");
    let here = exe.parent().expect("own folder").to_path_buf();
    let build = std::fs::read_to_string(here.join("adzim").join("build.json")).unwrap_or_default();
    let app = field(&build, "app_name").filter(|s| !s.is_empty()).unwrap_or_else(|| "VectorAI (Client)".into());
    let port: u16 = field(&build, "port").and_then(|p| p.parse().ok()).unwrap_or(7996);
    let engine = here.join(field(&build, "engine").filter(|s| !s.is_empty()).unwrap_or_else(|| "vectorcraft.exe".into()));
    // a client build (AiClient) or the editor's own app on Windows (adzim/build-windows.ps1: "client": false)
    let client = field(&build, "client").as_deref() != Some("false");

    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| here.clone());
    let data = base.join(&app);
    let dir = data.join("adzim");
    let _ = std::fs::create_dir_all(dir.join("inbox"));
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(|| here.clone());
    let _ = std::fs::create_dir_all(home.join("Adzim").join("VectorAI")); // where Adzim puts finished files

    if std::net::TcpListener::bind(("127.0.0.1", port)).is_err() {
        alert(&app, &format!("{app} is already open (port {port} is in use). Close the other one first."));
        return;
    }
    // a brain left from a crash, then a fresh start with an empty chat (the brain clears it when the app quits, too)
    end_brain(&dir);
    let _ = std::fs::write(dir.join("state.json"), r#"{"lines": [], "busy": false, "status": ""}"#);
    let _ = std::fs::write(dir.join("sessions.json"), "{}");
    for f in std::fs::read_dir(dir.join("inbox")).into_iter().flatten().flatten() {
        let _ = std::fs::remove_file(f.path());
    }
    for f in ["clear", "stop", "login", "login_cancel", "logout", "login.json"] {
        let _ = std::fs::remove_file(dir.join(f));
    }
    let app_log = dir.join("app.log");
    if app_log.is_file() {
        let _ = std::fs::rename(&app_log, dir.join("app.prev.log"));
    }

    // the app's own tools first on PATH, for the app, the brain and everything they start
    let tools = here.join("tools");
    let path = std::env::join_paths(std::iter::once(tools.clone()).chain(std::env::var_os("PATH").iter().flat_map(std::env::split_paths)))
        .unwrap_or_default();
    // what Agent's requests may read and write: every drive on this computer (the editor gave it full access); the home
    // below stays the root when no drive is found
    let drives: Vec<String> = (b'A'..=b'Z').map(|d| format!("{}:\\", d as char)).filter(|d| Path::new(d).is_dir()).collect();
    let mut app_cmd = Command::new(&engine);
    for d in &drives {
        app_cmd.arg(format!("--automation-read-root={d}")).arg(format!("--automation-write-root={d}"));
    }
    app_cmd
        .args(std::env::args_os().skip(1))
        .env("PATH", &path)
        .env("ADZIM_DIR", &dir)
        .env("ADZIM_TOOLS", &tools)
        .env("ADZIM_APP", "VektorKraf")
        .env("ADZIM_CLI", here.join("adzim").join("vectorcraft-cli.exe"))
        .env("ADZIM_CTL_PORT", port.to_string())
        .env("VECTORCRAFT_CONFIG_DIR", &data)
        .env("VECTORCRAFT_CONTROL_PORT", port.to_string())
        .env("VECTORCRAFT_CONTROL_TOKEN", token())
        // with no drive found above, the editor's home (the person at the keyboard is never confined)
        .env("VECTORCRAFT_AUTOMATION_READ_ROOT", &home)
        .env("VECTORCRAFT_AUTOMATION_WRITE_ROOT", &home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log_file(&app_log));
    if client {
        app_cmd.env("ADZIM_CLIENT", "1");
    }
    let status = app_cmd.spawn().and_then(|mut c| c.wait());
    if let Err(e) = &status {
        alert(&app, &format!("{app} could not start: {e}\n{}", engine.display()));
    }
    // the app is gone: its brain too (it also notices by itself, within a second)
    end_brain(&dir);
}
