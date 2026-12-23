//! VectorAI's launcher on Windows: what `adzim/app-launcher.zsh` does on the Mac.
//!
//! Installed as `<App>\VectorAI.exe` beside the engine (`vectorcraft.exe`), `adzim\` (the brain
//! `kraf_otak.py`, `build.json`, `vectorcraft-cli.exe`) and `tools\` (uv.exe, codex.exe): its own, or the suite's
//! `..\tools` (`tools_dir`). Claude Code is installed by the panel's first sign-in. It:
//! 1. reads `adzim\build.json`: `app_name`, `port`, `engine`;
//! 2. keeps the engine's settings in `%APPDATA%\<app_name>` and Adzim's chat in its `adzim\`, and starts the chat empty;
//! 3. opens the engine's control channel on `port` with a fresh token (64 hex), which Adzim's MCP server uses;
//! 4. puts `tools\` first on PATH, starts the app and waits. The Adzim panel starts the brain itself (through
//!    `tools\uv.exe`) and writes its pid to `adzim\brain.pid`; when the app quits, that brain is ended too.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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

/// Whether a VectorAI engine from this folder is running: Windows lets nobody open a running program's file for writing. By
/// its file, not its name: an official VectorCraft's `vectorcraft.exe` elsewhere on the PC is another program.
fn running(engine: &Path) -> bool {
    match std::fs::OpenOptions::new().write(true).open(engine) {
        Err(e) if e.raw_os_error() == Some(32) => true, // ERROR_SHARING_VIOLATION
        // a folder this account can't write to: by the name after all
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => name_running(engine),
        _ => false,
    }
}

/// Whether this app is open from any of its folders. One PC can have it twice (AI Suite's and the app's own setup), and
/// both use the same settings and the same brain: `engines.txt` in `dir` names every engine file that was started.
fn open_anywhere(dir: &Path, engine: &Path) -> bool {
    let list = dir.join("engines.txt");
    let known = std::fs::read_to_string(&list).unwrap_or_default();
    let mut paths: Vec<&str> = known.lines().filter(|l| Path::new(l).is_file()).collect();
    let me = engine.to_string_lossy();
    if !paths.contains(&me.as_ref()) {
        paths.push(&me);
        // whole or not at all: another copy may be reading it
        let new = dir.join(format!("engines.{}.tmp", std::process::id()));
        if std::fs::write(&new, paths.join("\n")).is_ok() && std::fs::rename(&new, &list).is_err() {
            let _ = std::fs::remove_file(&new);
        }
    }
    paths.iter().any(|p| running(Path::new(p)))
}

/// Whether any program with the engine's file name is running.
fn name_running(engine: &Path) -> bool {
    let name = engine.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    no_window(Command::new("tasklist").args(["/FI", &format!("IMAGENAME eq {name}"), "/FO", "CSV", "/NH"]).stdin(Stdio::null()).stderr(Stdio::null()))
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains(&format!("\"{name}\"")))
        .unwrap_or(false)
}

/// `s` as a JSON string.
fn json(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Sends each request to the open app's control channel, one line each, and stops at the first one it does not do.
fn ask(port: u16, requests: &[String]) -> std::io::Result<()> {
    let mut app = std::net::TcpStream::connect_timeout(&std::net::SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_secs(1))?;
    app.set_read_timeout(Some(Duration::from_secs(70)))?; // the app gives up on a request after a minute
    let mut replies = BufReader::new(app.try_clone()?);
    for r in requests {
        app.write_all(format!("{r}\n").as_bytes())?;
        let mut reply = String::new();
        replies.read_line(&mut reply)?;
        if !reply.replace(' ', "").contains("\"ok\":true") {
            return Err(std::io::Error::other(reply));
        }
    }
    Ok(())
}

/// The files on this command line, as full paths (the open app has another working folder).
fn files() -> Vec<String> {
    std::env::args_os()
        .skip(1)
        .filter(|a| !a.to_string_lossy().starts_with('-'))
        .map(|a| std::path::absolute(&a).unwrap_or_else(|_| PathBuf::from(a)).to_string_lossy().into_owned())
        .collect()
}

/// What asks the open VectorAI for `files`: each opens as a document of its own beside the open ones (nothing is closed),
/// then the window comes to the front.
fn open_requests(token: &str, files: &[String]) -> Vec<String> {
    let request = |method: &str, params: &str| format!("{{\"id\": 1, \"method\": \"{method}\", \"params\": {params}}}");
    let open = |f: &String| request("engine.execute", &format!("{{\"command\": \"document.open\", \"params\": {{\"path\": {}}}}}", json(f)));
    std::iter::once(request("auth", &format!("{{\"token\": {}}}", json(token))))
        .chain(files.iter().map(open))
        .chain(std::iter::once(request("ui.focus", "{}")))
        .collect()
}

/// The folder with uv.exe, codex.exe and the other tools: the app's own `tools\` when it has one (its folder copied
/// alone), else the one the suite's apps share, beside their folders.
fn tools_dir(here: &Path) -> PathBuf {
    let own = here.join("tools");
    match here.parent() {
        Some(suite) if !own.join("uv.exe").is_file() => suite.join("tools"),
        _ => own,
    }
}

fn main() {
    let exe = std::env::current_exe().expect("own path");
    let here = exe.parent().expect("own folder").to_path_buf();
    let build = std::fs::read_to_string(here.join("adzim").join("build.json")).unwrap_or_default();
    let app = field(&build, "app_name").filter(|s| !s.is_empty()).unwrap_or_else(|| "VectorAI".into());
    let port: u16 = field(&build, "port").and_then(|p| p.parse().ok()).unwrap_or(7994);
    let engine = here.join(field(&build, "engine").filter(|s| !s.is_empty()).unwrap_or_else(|| "vectorcraft.exe".into()));

    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| here.clone());
    let data = base.join(&app);
    let dir = data.join("adzim");
    let _ = std::fs::create_dir_all(dir.join("inbox"));
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(|| here.clone());
    let _ = std::fs::create_dir_all(home.join("Adzim").join("VectorAI")); // where Adzim puts finished files

    // open already: it gets the files (it may only just have been started: its channel answers within seconds)
    if open_anywhere(&dir, &engine) {
        let files = files();
        let start = Instant::now();
        let given = !files.is_empty()
            && loop {
                let token = std::fs::read_to_string(dir.join("token")).unwrap_or_default();
                match ask(port, &open_requests(token.trim(), &files)) {
                    Ok(()) => break true,
                    // not listening yet
                    Err(e) if matches!(e.kind(), ErrorKind::ConnectionRefused | ErrorKind::TimedOut) && start.elapsed() < Duration::from_secs(20) => {
                        std::thread::sleep(Duration::from_millis(500));
                    }
                    Err(_) => break false,
                }
            };
        if files.is_empty() {
            alert(&app, &format!("{app} is already open. Close it first to open it again."));
        } else if !given {
            alert(&app, &format!("{app} is already open and could not open this file:\n{}\n\nOpen it from {app}'s File menu.", files.join("\n")));
        }
        return;
    }
    if std::net::TcpListener::bind(("127.0.0.1", port)).is_err() {
        alert(&app, &format!("{app} can't start: another program is using port {port}. Close that program first."));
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

    // the tools first on PATH, for the app, the brain and everything they start
    let tools = tools_dir(&here);
    let path = std::env::join_paths(std::iter::once(tools.clone()).chain(std::env::var_os("PATH").iter().flat_map(std::env::split_paths)))
        .unwrap_or_default();
    // what Agent's requests may read and write: every drive on this computer (the editor gave it full access); the home
    // below stays the root when no drive is found
    let drives: Vec<String> = (b'A'..=b'Z').map(|d| format!("{}:\\", d as char)).filter(|d| Path::new(d).is_dir()).collect();
    // kept for a later launch, which hands its files to this window
    let tok = token();
    let _ = std::fs::write(dir.join("token"), &tok);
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
        .env("VECTORCRAFT_CONTROL_TOKEN", &tok)
        // with no drive found above, the editor's home (the person at the keyboard is never confined)
        .env("VECTORCRAFT_AUTOMATION_READ_ROOT", &home)
        .env("VECTORCRAFT_AUTOMATION_WRITE_ROOT", &home)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log_file(&app_log));
    let status = app_cmd.spawn().and_then(|mut c| c.wait());
    if let Err(e) = &status {
        alert(&app, &format!("{app} could not start: {e}\n{}", engine.display()));
    }
    // the app is gone: its brain too (it also notices by itself, within a second)
    end_brain(&dir);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_apps_own_tools_win_over_the_shared_ones() {
        let suite = std::env::temp_dir().join(format!("vectorai-tools-test-{}", std::process::id()));
        let app = suite.join("App");
        std::fs::create_dir_all(app.join("tools")).unwrap();
        assert_eq!(tools_dir(&app), suite.join("tools"), "a tools folder without uv.exe is not one");
        std::fs::write(app.join("tools").join("uv.exe"), "").unwrap();
        assert_eq!(tools_dir(&app), app.join("tools"));
        let _ = std::fs::remove_dir_all(&suite);
    }

    #[test]
    fn a_windows_path_survives_in_a_request() {
        let r = open_requests("t", &["C:\\My \"cut\"\\a.svg".to_string()]).join("\n");
        assert!(r.contains(r#""C:\\My \"cut\"\\a.svg""#), "{r}");
    }

    #[test]
    fn an_engine_counts_as_running_by_its_file_not_its_name() {
        let dir = std::env::temp_dir().join(format!("vectorai-running-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // this test's own program is running; a copy of it with the same name is not
        let me = std::env::current_exe().unwrap();
        let copy = dir.join(me.file_name().unwrap());
        std::fs::copy(&me, &copy).unwrap();
        assert!(running(&me) && !running(&copy));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_second_copy_of_the_app_sees_the_first_one_open() {
        let dir = std::env::temp_dir().join(format!("vektorkraf-two-copies-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // this test's own program is the open copy; the other one is a copy of it that does not run
        let me = std::env::current_exe().unwrap();
        let copy = dir.join(me.file_name().unwrap());
        std::fs::copy(&me, &copy).unwrap();
        assert!(!open_anywhere(&dir, &copy), "nothing is open yet");
        assert!(open_anywhere(&dir, &me) && open_anywhere(&dir, &copy));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
