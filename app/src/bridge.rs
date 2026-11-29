use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use rune::AppHandle;
use serde_json::{json, Value};

use crate::{
    protocol::Wire,
    state::{apply_event, apply_response, apply_server_request, push_diagnostic, State},
};

/// Folder containing the running executable. Release bundles keep the compiled
/// agent next to it; development builds fall back to the source tree.
fn app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// User config lives beside `settings.json`, so a release never writes into
/// Program Files or a read-only app bundle.
fn user_config_dir() -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".runemaxx")
}

fn find_env_example(app_dir: &Path) -> Option<PathBuf> {
    app_dir
        .ancestors()
        .take(4)
        .map(|dir| dir.join(".env.example"))
        .find(|path| path.is_file())
}

fn ensure_env_file(config_dir: &Path, app_dir: &Path) {
    let env_path = config_dir.join(".env");
    if env_path.exists() {
        return;
    }
    let Some(example) = find_env_example(app_dir) else {
        return;
    };
    let Ok(contents) = fs::read_to_string(example) else {
        return;
    };
    if fs::create_dir_all(config_dir).is_ok() {
        let _ = fs::write(env_path, contents);
    }
}

enum AgentLaunch {
    /// `bun run <path>` — source checkouts and explicit TS/JS overrides.
    Bun(PathBuf),
    /// Standalone compiled executable — release bundles.
    Native(PathBuf),
}

impl AgentLaunch {
    fn path(&self) -> &Path {
        match self {
            Self::Bun(path) | Self::Native(path) => path,
        }
    }
}

fn needs_bun(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|ext| ext.to_str()),
        Some("ts" | "js" | "mjs" | "cjs")
    )
}

fn resolve_agent(app_dir: &Path) -> Result<AgentLaunch, String> {
    if let Some(raw) = std::env::var_os("QFLOW_AGENT") {
        let path = PathBuf::from(raw);
        if path.as_os_str().is_empty() {
            return Err("QFLOW_AGENT is set but empty".into());
        }
        if !path.is_file() {
            return Err(format!("QFLOW_AGENT does not exist: {}", path.display()));
        }
        return Ok(if needs_bun(&path) {
            AgentLaunch::Bun(path)
        } else {
            AgentLaunch::Native(path)
        });
    }

    let bundled = app_dir.join(if cfg!(windows) { "maxx-agent.exe" } else { "maxx-agent" });
    if bundled.is_file() {
        return Ok(AgentLaunch::Native(bundled));
    }

    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../agent/main.ts");
    Ok(AgentLaunch::Bun(source))
}

/// Owns the Bun/qflow child process and its newline-delimited JSON channel.
/// All process I/O happens on worker threads; the UI only sees `AppHandle` updates.
#[derive(Clone)]
#[allow(dead_code)]
pub struct Bridge {
    writer: Arc<Mutex<BufWriter<ChildStdin>>>,
    child: Arc<Mutex<Child>>,
    pending: Arc<Mutex<HashMap<u64, String>>>,
    next: Arc<AtomicU64>,
}

impl Bridge {
    pub fn start(handle: AppHandle<State>) -> Result<Self, String> {
        let app_dir = app_dir();
        let launch = resolve_agent(&app_dir)?;
        let config_dir = user_config_dir();
        let native = matches!(&launch, AgentLaunch::Native(_));
        if native {
            ensure_env_file(&config_dir, &app_dir);
        }

        // The child inherits RUNEMAX_HOME / QFLOW_CWD from the launcher. Do not invent a
        // QFLOW_CWD here: that would override the MAXX home folder the user selected.
        let shown = launch.path().display().to_string();
        let mut command = match launch {
            AgentLaunch::Bun(path) => {
                let mut command = Command::new("bun");
                command.arg("run").arg(path);
                command
            }
            AgentLaunch::Native(path) => {
                let mut command = Command::new(path);
                // Bun's compiled executables autoload `.env` from their working directory.
                command.current_dir(config_dir);
                command
            }
        };
        #[cfg(windows)]
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW: prevent a stray console window
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("Cannot start agent `{shown}`: {error}"))?;

        let stdin = child.stdin.take().ok_or("agent stdin is not piped")?;
        let stdout = child.stdout.take().ok_or("agent stdout is not piped")?;
        let stderr = child.stderr.take().ok_or("agent stderr is not piped")?;

        let stderr_handle = handle.clone();
        std::thread::spawn(move || {
            let reader = BufReader::new(stderr);
            for line in reader.lines().map_while(Result::ok) {
                eprintln!("[runemaxx] {line}");
                let lower = line.to_lowercase();
                if lower.contains("error") || lower.contains("fail") || lower.contains("panic") || lower.contains("warn") {
                    stderr_handle.update_if(move |state, _tx| {
                        push_diagnostic(state, format!("[runemaxx] {line}"));
                        true
                    });
                }
            }
        });

        let bridge = Bridge {
            writer: Arc::new(Mutex::new(BufWriter::new(stdin))),
            child: Arc::new(Mutex::new(child)),
            pending: Arc::new(Mutex::new(HashMap::new())),
            next: Arc::new(AtomicU64::new(1)),
        };

        let reader_bridge = bridge.clone();
        std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                let Ok(message) = serde_json::from_str::<Wire>(&line) else {
                    eprintln!("[bridge] bad line: {line}");
                    continue;
                };
                match message {
                    Wire::Evt { method, params } => {
                        handle.update_if(move |state, _tx| {
                            apply_event(state, &method, &params);
                            true
                        });
                    }
                    Wire::Req { id, method, params } => {
                        handle.update_if(move |state, _tx| {
                            apply_server_request(state, id, &method, &params);
                            true
                        });
                    }
                    Wire::Res { id, ok, result, error } => {
                        let method = reader_bridge.pending.lock().ok().and_then(|mut p| p.remove(&id));
                        if let Some(method) = method {
                            handle.update_if(move |state, _tx| {
                                apply_response(state, &method, id, ok, &result, error.as_deref());
                                true
                            });
                        }
                    }
                }
            }
            handle.update_if(|state, _tx| {
                state.status = "runemaxx agent exited".into();
                state.busy = false;
                true
            });
        });

        Ok(bridge)
    }

    fn send(&self, wire: Wire) {
        let line = match serde_json::to_string(&wire) {
            Ok(line) => line,
            Err(error) => {
                eprintln!("[bridge] serialize error: {error}");
                return;
            }
        };
        if let Ok(mut writer) = self.writer.lock() {
            let _ = writeln!(writer, "{line}");
            let _ = writer.flush();
        }
    }

    /// Fire a request; its response is routed to `apply_response` by method name.
    pub fn request(&self, method: &str, params: Value) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut pending) = self.pending.lock() {
            pending.insert(id, method.to_owned());
        }
        self.send(Wire::req(id, method, params));
        id
    }

    /// Answer a server-initiated approval request.
    pub fn respond(&self, id: u64, ok: bool, result: Value) {
        self.send(Wire::res(id, ok, result, None));
    }

    #[allow(dead_code)]
    pub fn shutdown(&self) {
        self.request("shutdown", json!({}));
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
        }
    }
}
