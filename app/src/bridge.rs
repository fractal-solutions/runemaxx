use std::{
    collections::HashMap,
    io::{BufRead, BufReader, BufWriter, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};

use rune::AppHandle;
use serde_json::{json, Value};

use crate::{
    protocol::Wire,
    state::{apply_event, apply_response, apply_server_request, push_diagnostic, State},
};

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
        let manifest = env!("CARGO_MANIFEST_DIR");
        let default_agent = format!("{manifest}/../agent/main.ts");
        let agent = std::env::var("QFLOW_AGENT").unwrap_or(default_agent);

        // The child inherits RUNEMAX_HOME / QFLOW_CWD from the launcher. Do not invent a
        // QFLOW_CWD here: that would override the MAXX home folder the user selected.
        let mut child = Command::new("bun")
            .arg("run")
            .arg(&agent)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("Cannot start `bun run {agent}`: {error}"))?;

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
