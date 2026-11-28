use std::path::PathBuf;

use rune::{FileDialogOptions, Image, ImageCache, TextEdit, Tx};
use rune_kit::diff::{DiffState, FileDiff};
use rune_kit::shell::PaneState;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{bridge::Bridge, theme};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
    Tool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApprovalMode {
    #[default]
    Ask,
    Auto,
    Locked,
}

/// Explicit turn phase. `busy` alone could not tell a retry from a fresh run or a stop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TurnPhase {
    #[default]
    Idle,
    Running,
    Retrying,
    Waiting,
    Failed,
}

impl TurnPhase {
    pub fn label(self) -> &'static str {
        match self {
            TurnPhase::Idle => "READY",
            TurnPhase::Running => "RUNNING",
            TurnPhase::Retrying => "RETRYING",
            TurnPhase::Waiting => "WAITING",
            TurnPhase::Failed => "STOPPED",
        }
    }
}

impl ApprovalMode {
    pub fn label(self) -> &'static str {
        match self {
            ApprovalMode::Ask => "Ask",
            ApprovalMode::Auto => "Auto",
            ApprovalMode::Locked => "Locked",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            ApprovalMode::Ask => "Ask every action",
            ApprovalMode::Auto => "Routine actions flow",
            ApprovalMode::Locked => "Nothing bypasses a prompt",
        }
    }

    /// Wire value must match the agent's lowercase enum, not the display label.
    pub fn wire(self) -> &'static str {
        match self {
            ApprovalMode::Ask => "ask",
            ApprovalMode::Auto => "auto",
            ApprovalMode::Locked => "locked",
        }
    }

    fn next(self) -> Self {
        match self {
            ApprovalMode::Ask => ApprovalMode::Auto,
            ApprovalMode::Auto => ApprovalMode::Locked,
            ApprovalMode::Locked => ApprovalMode::Ask,
        }
    }
}

#[derive(Clone)]
pub struct ChatMessage {
    pub id: String,
    pub role: Role,
    pub text: String,
    pub streaming: bool,
    pub name: String,
    pub args: Value,
    pub result: Option<Value>,
    pub diff: Option<DiffPayload>,
    pub error: Option<String>,
}

impl ChatMessage {
    pub(crate) fn new(id: String, role: Role) -> Self {
        ChatMessage {
            id,
            role,
            text: String::new(),
            streaming: false,
            name: String::new(),
            args: Value::Null,
            result: None,
            diff: None,
            error: None,
        }
    }
}

#[derive(Clone)]
pub struct DiffPayload {
    pub path: String,
    pub before: String,
    pub after: String,
}

pub struct AppDiff {
    pub path: String,
    pub state: DiffState,
}

impl AppDiff {
    fn new(payload: &DiffPayload) -> Self {
        AppDiff {
            path: payload.path.clone(),
            state: DiffState::new(vec![FileDiff::from_texts(
                payload.path.clone(),
                &payload.before,
                &payload.after,
            )]),
        }
    }
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionMeta {
    pub id: String,
    #[serde(default = "default_title")]
    pub title: String,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub running: bool,
    #[serde(default)]
    pub approval_mode: ApprovalMode,
    #[serde(default)]
    pub preview: String,
}

fn default_title() -> String {
    "New session".into()
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInfo {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub default_model: String,
    #[serde(default)]
    pub models: Vec<String>,
    #[serde(default)]
    pub needs_key: bool,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    pub name: String,
    pub path: String,
}

#[derive(Clone)]
pub struct Approval {
    pub wire_id: u64,
    #[allow(dead_code)]
    pub id: String,
    #[allow(dead_code)]
    pub session_id: String,
    pub tool: String,
    pub reason: String,
    pub preview: String,
    pub dangerous: bool,
}

pub struct State {
    pub cwd: String,
    pub maxx_home: String,
    pub projects: Vec<ProjectInfo>,
    pub provider: String,
    pub model: String,
    pub has_key: bool,
    pub auto_approve: bool,
    pub providers: Vec<ProviderInfo>,
    pub sessions: Vec<SessionMeta>,
    pub selected: String,
    pub messages: Vec<ChatMessage>,
    pub approvals: Vec<Approval>,
    pub busy: bool,
    pub phase: TurnPhase,
    pub can_retry: bool,
    pub status: String,
    pub diagnostics: Vec<String>,
    pub pending_session_get: Option<String>,
    pub draft: TextEdit,
    pub api_key_edit: TextEdit,
    pub new_project_edit: TextEdit,
    pub pending_delete: Option<ProjectInfo>,
    pub delete_confirm_edit: TextEdit,
    pub maxx_home_edit: TextEdit,
    pub diff: Option<AppDiff>,
    pub show_settings: bool,
    pub sidebar: PaneState,
    pub inspector: PaneState,
    pub bridge: Option<Bridge>,
    pub dark: bool,
    /** The Maxx brand mark, decoded once at startup from the same icon as the taskbar. */
    pub logo: Option<Image>,
    pub logo_cache: Option<ImageCache>,
}

impl State {
    pub fn selected_mode(&self) -> ApprovalMode {
        self.sessions
            .iter()
            .find(|session| session.id == self.selected)
            .map_or(ApprovalMode::default(), |session| session.approval_mode)
    }
}

fn default_home() -> String {
    std::env::var("RUNEMAX_HOME")
        .or_else(|_| std::env::var("QFLOW_CWD"))
        .unwrap_or_else(|_| {
            std::env::current_dir()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|_| ".".into())
        })
}

impl Default for State {
    fn default() -> Self {
        let home = default_home();
        State {
            cwd: home.clone(),
            maxx_home: home,
            projects: Vec::new(),
            provider: String::new(),
            model: String::new(),
            has_key: false,
            auto_approve: false,
            providers: Vec::new(),
            sessions: Vec::new(),
            selected: String::new(),
            messages: Vec::new(),
            approvals: Vec::new(),
            busy: false,
            phase: TurnPhase::Idle,
            can_retry: false,
            status: "Connecting to runemaxx agent…".into(),
            diagnostics: Vec::new(),
            pending_session_get: None,
            draft: TextEdit::new(""),
            api_key_edit: TextEdit::new(""),
            new_project_edit: TextEdit::new(""),
            pending_delete: None,
            delete_confirm_edit: TextEdit::new(""),
            maxx_home_edit: TextEdit::new(""),
            diff: None,
            show_settings: false,
            sidebar: PaneState::new(248.0).range(180.0, 420.0),
            inspector: PaneState::new(380.0).range(260.0, 640.0),
            bridge: None,
            dark: theme::load_dark(),
            logo: None,
            logo_cache: None,
        }
    }
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or("").to_owned()
}

fn bool_value(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// Wire tool names use `[A-Za-z0-9_-]` for OpenAI-compatible providers; show dots in the UI.
pub fn tool_label(name: &str) -> String {
    name.replacen('_', ".", 1)
}

pub fn push_diagnostic(state: &mut State, message: impl Into<String>) {
    let message = message.into().trim().to_owned();
    if message.is_empty() {
        return;
    }
    state.diagnostics.push(message);
    if state.diagnostics.len() > 200 {
        state.diagnostics.remove(0);
    }
}

pub fn clear_diagnostics(state: &mut State) {
    state.diagnostics.clear();
    state.status = "Diagnostics cleared".into();
}

pub fn diagnostics_text(state: &State) -> String {
    state.diagnostics.join("\n")
}

fn upsert_session(sessions: &mut Vec<SessionMeta>, value: &Value) {
    let Ok(meta) = serde_json::from_value::<SessionMeta>(value.clone()) else { return };
    if let Some(existing) = sessions.iter_mut().find(|s| s.id == meta.id) {
        *existing = meta;
    } else {
        sessions.push(meta);
    }
}

fn patch_session(state: &mut State, id: &str, running: Option<bool>, preview: Option<&str>) {
    if id.is_empty() {
        return;
    }
    if let Some(session) = state.sessions.iter_mut().find(|s| s.id == id) {
        if let Some(running) = running {
            session.running = running;
        }
        if let Some(preview) = preview {
            session.preview = preview.to_owned();
        }
    }
}

fn relevant_event(state: &State, params: &Value) -> bool {
    params.get("sessionId")
        .and_then(Value::as_str)
        .map_or(true, |id| id.is_empty() || id == state.selected)
}

fn request_session(state: &mut State, id: &str) {
    if id.is_empty() {
        return;
    }
    state.pending_session_get = Some(id.to_owned());
    if let Some(bridge) = bridge(state) {
        bridge.request("session.get", json!({ "id": id }));
    }
}

fn sync_busy(state: &mut State) {
    state.busy = state.sessions.iter()
        .find(|session| session.id == state.selected)
        .map_or(state.busy, |session| session.running);
}

fn apply_config(state: &mut State, value: &Value) {
    if let Some(provider) = value.get("provider").and_then(Value::as_str) {
        state.provider = provider.to_owned();
    }
    if let Some(model) = value.get("model").and_then(Value::as_str) {
        state.model = model.to_owned();
    }
    if let Some(cwd) = value.get("cwd").and_then(Value::as_str) {
        state.cwd = cwd.to_owned();
    }
    if let Some(home) = value.get("maxxHome").and_then(Value::as_str) {
        state.maxx_home = home.to_owned();
    }
    if let Some(has_key) = value.get("hasKey").and_then(Value::as_bool) {
        state.has_key = has_key;
    }
    if let Some(auto) = value.get("autoApprove").and_then(Value::as_bool) {
        state.auto_approve = auto;
    }
}

fn apply_workspace(state: &mut State, value: &Value) {
    apply_config(state, value);
    if let Some(projects) = value.get("projects").and_then(Value::as_array) {
        state.projects = projects.iter()
            .filter_map(|p| serde_json::from_value::<ProjectInfo>(p.clone()).ok())
            .collect();
    }
}

fn message_from_value(value: &Value) -> Option<ChatMessage> {
    let id = text(value, "id");
    let id = if id.is_empty() { format!("m-{}", value.get("role")?) } else { id };
    let role = match text(value, "role").as_str() {
        "user" => Role::User,
        "tool" => Role::Tool,
        _ => Role::Assistant,
    };
    let mut message = ChatMessage::new(id, role);
    message.text = text(value, "text");
    message.streaming = bool_value(value, "streaming");
    message.name = text(value, "name");
    message.args = value.get("args").cloned().unwrap_or(Value::Null);
    message.result = value.get("result").cloned();
    message.error = value.get("error").and_then(Value::as_str).map(str::to_owned);
    message.diff = value.get("diff").and_then(Value::as_object).map(|diff| DiffPayload {
        path: text(&Value::Object(diff.clone()), "path"),
        before: text(&Value::Object(diff.clone()), "before"),
        after: text(&Value::Object(diff.clone()), "after"),
    });
    Some(message)
}

/// Apply one agent → UI event.
pub fn apply_event(state: &mut State, method: &str, params: &Value) {
    match method {
        "config.changed" => apply_config(state, params),
        "workspace.changed" => apply_workspace(state, params),
        "session.added" | "session.updated" => {
            let selected = state.selected.clone();
            upsert_session(&mut state.sessions, params);
            if selected.is_empty() {
                state.selected = state.sessions.first().map(|s| s.id.clone()).unwrap_or_default();
            }
            sync_busy(state);
        }
        "turn.start" if relevant_event(state, params) => {
            let session_id = text(params, "sessionId");
            let replay = bool_value(params, "replay");
            patch_session(state, &session_id, Some(true), Some("working…"));
            state.busy = true;
            state.phase = TurnPhase::Running;
            state.can_retry = false;
            state.status = if replay {
                "Replaying the same request — turn is active.".into()
            } else {
                "Turn is active — streaming or using tools.".into()
            };
            if state.selected.is_empty() {
                state.selected = session_id;
            }
        }
        "assistant.start" if relevant_event(state, params) => {
            let id = text(params, "id");
            let mut message = ChatMessage::new(id, Role::Assistant);
            message.streaming = true;
            state.messages.push(message);
        }
        "assistant.delta" if relevant_event(state, params) => {
            let id = text(params, "id");
            let delta = text(params, "delta");
            if let Some(message) = state.messages.iter_mut().rev().find(|m| m.id == id && m.role == Role::Assistant) {
                message.text.push_str(&delta);
            }
        }
        "assistant.end" if relevant_event(state, params) => {
            let id = text(params, "id");
            if let Some(message) = state.messages.iter_mut().rev().find(|m| m.id == id && m.role == Role::Assistant) {
                message.text = text(params, "text");
                message.streaming = false;
            }
        }
        "llm.retry" if relevant_event(state, params) => {
            let id = text(params, "id");
            if let Some(message) = state.messages.iter_mut().rev().find(|m| m.id == id && m.role == Role::Assistant) {
                message.text.clear();
                message.streaming = true;
            }
            let attempt = params.get("attempt").and_then(Value::as_u64).unwrap_or(1);
            let max = params.get("maxAttempts").and_then(Value::as_u64).unwrap_or(1);
            let kind = text(params, "kind");
            state.busy = true;
            state.phase = TurnPhase::Retrying;
            state.status = format!(
                "Connection stalled ({kind}) — retrying {attempt}/{max}. Turn is still active; do not resend."
            );
            push_diagnostic(state, format!("Retry {attempt}/{max} after {kind}: {}", text(params, "error")));
        }
        "tool.start" if relevant_event(state, params) => {
            let mut message = ChatMessage::new(text(params, "id"), Role::Tool);
            message.name = text(params, "name");
            message.args = params.get("args").cloned().unwrap_or(Value::Null);
            state.messages.push(message);
        }
        "tool.end" if relevant_event(state, params) => {
            let id = text(params, "id");
            let diff = params.get("diff").and_then(Value::as_object).map(|d| DiffPayload {
                path: text(&Value::Object(d.clone()), "path"),
                before: text(&Value::Object(d.clone()), "before"),
                after: text(&Value::Object(d.clone()), "after"),
            });
            if let Some(message) = state.messages.iter_mut().rev().find(|m| m.id == id && m.role == Role::Tool) {
                message.result = params.get("result").cloned();
                message.error = params.get("error").and_then(Value::as_str).map(str::to_owned);
                message.diff = diff.clone();
            }
            if let Some(error) = params.get("error").and_then(Value::as_str) {
                push_diagnostic(state, format!("{}: {}", tool_label(&text(params, "name")), error));
            }
            if let Some(payload) = diff {
                state.diff = Some(AppDiff::new(&payload));
                state.status = format!("Changed {}", payload.path);
            }
        }
        "turn.end" if relevant_event(state, params) => {
            let session_id = text(params, "sessionId");
            let ok = bool_value(params, "ok");
            let kind = text(params, "kind");
            let retryable = bool_value(params, "retryable") && bool_value(params, "replayable");
            state.busy = false;
            state.can_retry = !ok && retryable;
            state.phase = if ok { TurnPhase::Idle } else { TurnPhase::Failed };
            state.status = if ok {
                "Done — nothing is running.".into()
            } else {
                let error = text(params, "error");
                push_diagnostic(state, format!("Turn stopped ({kind}): {error}"));
                let headline = match kind.as_str() {
                    "timeout" => "Stopped after a connection timeout.",
                    "connection" => "Stopped after a connection failure.",
                    "cancelled" => "Stopped by you.",
                    _ => "Stopped: the turn failed.",
                };
                let next = if retryable {
                    "Use Retry to replay the same request, or Send to start a new one."
                } else {
                    "Send a new request to continue."
                };
                format!("{headline} Nothing is running. {next}")
            };
            patch_session(state, &session_id, Some(false), Some(if ok { "Done" } else { "Stopped" }));
        }
        _ => {}
    }
}

/// Apply an agent → UI request (currently only approval gates).
pub fn apply_server_request(state: &mut State, wire_id: u64, method: &str, params: &Value) {
    if method != "approval.request" || !relevant_event(state, params) {
        return;
    }
    state.approvals.push(Approval {
        wire_id,
        id: text(params, "id"),
        session_id: text(params, "sessionId"),
        tool: text(params, "tool"),
        reason: text(params, "reason"),
        preview: text(params, "preview"),
        dangerous: bool_value(params, "dangerous"),
    });
    state.busy = true;
    state.phase = TurnPhase::Waiting;
    state.status = format!(
        "Waiting for your approval: {}. The turn is paused, not running.",
        tool_label(&text(params, "tool"))
    );
}

/// Apply a UI → agent response, identified by the request method.
pub fn apply_response(
    state: &mut State,
    method: &str,
    _id: u64,
    ok: bool,
    result: &Value,
    error: Option<&str>,
) {
    if !ok {
        let message = format!("{} failed: {}", method, error.unwrap_or("unknown error"));
        push_diagnostic(state, &message);
        state.busy = false;
        if matches!(method, "prompt" | "session.retry") {
            // The turn never started, so there is nothing to retry or stop.
            state.phase = TurnPhase::Failed;
            state.can_retry = false;
            state.status = format!("Turn did not start: {message} Nothing is running. Send a new request to continue.");
        } else {
            state.status = message;
        }
        return;
    }
    match method {
        "initialize" => {
            if let Some(providers) = result.get("providers").and_then(Value::as_array) {
                state.providers = providers.iter().filter_map(|p| serde_json::from_value(p.clone()).ok()).collect();
            }
            apply_workspace(state, result);
            state.status = "Ready · runemaxx agent connected".into();
        }
        "config.set" => {
            let config = result.get("config").unwrap_or(result);
            apply_workspace(state, config);
            state.status = "Configuration updated".into();
        }
        "workspace.list" | "workspace.create" | "workspace.select" | "workspace.delete" => {
            apply_workspace(state, result);
            state.status = match method {
                "workspace.create" => format!(
                    "Created project folder · {} — now working in it.",
                    result.get("name").and_then(Value::as_str).unwrap_or("project")
                ),
                "workspace.select" => format!(
                    "Working in project · {}",
                    result.get("cwd").and_then(Value::as_str).unwrap_or(&state.cwd)
                ),
                "workspace.delete" => {
                    state.diff = None;
                    format!(
                        "Deleted project folder · {} — now working in MAXX home.",
                        text(result, "deleted")
                    )
                }
                _ => "Projects synced".into(),
            };
        }
        "workspace.export" => {
            let name = text(result, "name");
            let destination = text(result, "path");
            let files = result.get("fileCount").and_then(Value::as_u64).unwrap_or(0);
            let bytes = result.get("bytes").and_then(Value::as_u64).unwrap_or(0);
            state.status = format!(
                "Exported {} · {files} files · {:.0} KB → {destination}",
                if name.is_empty() { "project" } else { &name },
                bytes as f64 / 1024.0,
            );
        }
        "session.list" => {
            if let Some(list) = result.as_array() {
                state.sessions = list.iter().filter_map(|s| serde_json::from_value(s.clone()).ok()).collect();
                state.sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
                if state.selected.is_empty() {
                    state.selected = state.sessions.first().map(|s| s.id.clone()).unwrap_or_default();
                }
                let selected = state.selected.clone();
                request_session(state, &selected);
            }
        }
        "session.get" => {
            let requested = state.pending_session_get.take();
            let selected = state.selected.clone();
            if requested.as_deref().unwrap_or("") != selected && requested.is_some() {
                return;
            }
            if let Some(messages) = result.get("messages").and_then(Value::as_array) {
                state.messages = messages.iter().filter_map(message_from_value).collect();
                state.diff = None;
            }
        }
        "session.new" => {
            upsert_session(&mut state.sessions, result);
            let id = result.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
            state.selected = id.clone();
            state.messages.clear();
            state.diff = None;
            request_session(state, &id);
            state.status = "New session ready".into();
        }
        "session.setApproval" => {
            upsert_session(&mut state.sessions, result);
            state.status = format!("Approval: {}", text(result, "approvalMode"));
        }
        "session.updated" => upsert_session(&mut state.sessions, result),
        "prompt" => {
            state.busy = true;
            state.phase = TurnPhase::Running;
            state.can_retry = false;
            state.status = "Turn accepted — running now.".into();
        }
        "session.retry" => {
            state.busy = true;
            state.phase = TurnPhase::Retrying;
            state.can_retry = false;
            state.status = "Replaying the same request — turn is active.".into();
        }
        "cancel" => {
            // The agent confirms with turn.end; until then the turn is still active.
            state.status = "Stop request sent — waiting for the agent to confirm it stopped.".into();
        }
        _ => {}
    }
}

fn bridge(state: &mut State) -> Option<Bridge> {
    state.bridge.clone()
}

pub fn send_prompt(state: &mut State, _tx: &mut Tx) {
    let body = state.draft.text.trim().to_owned();
    if body.is_empty() || state.busy {
        return;
    }
    let session_id = state.selected.clone();
    state.messages.push(ChatMessage {
        id: format!("local-{}", now()),
        role: Role::User,
        text: body.clone(),
        ..ChatMessage::new(String::new(), Role::User)
    });
    state.draft = TextEdit::new("");
    state.busy = true;
    state.phase = TurnPhase::Running;
    state.can_retry = false;
    state.status = "Turn accepted — running now.".into();
    if let Some(bridge) = bridge(state) {
        bridge.request("prompt", json!({ "sessionId": session_id, "text": body }));
    }
}

/// Replay the same user request after a timeout/connection failure. Rewinds the visible
/// transcript so the user does not see a duplicate prompt or a stale failure message.
pub fn retry_turn(state: &mut State) {
    if !state.can_retry || state.busy {
        return;
    }
    if let Some(index) = state.messages.iter().rposition(|message| message.role == Role::User) {
        state.messages.truncate(index + 1);
    }
    state.diff = None;
    state.busy = true;
    state.phase = TurnPhase::Retrying;
    state.can_retry = false;
    state.status = "Replaying the same request — turn is active, do not resend.".into();
    let session_id = state.selected.clone();
    if let Some(bridge) = bridge(state) {
        bridge.request("session.retry", json!({ "sessionId": session_id }));
    }
}

pub fn new_session(state: &mut State) {
    if let Some(bridge) = bridge(state) {
        bridge.request("session.new", json!({}));
    }
    state.can_retry = false;
    state.phase = TurnPhase::Idle;
}

pub fn select_session(state: &mut State, id: String) {
    if state.selected == id {
        return;
    }
    state.selected = id.clone();
    state.messages.clear();
    state.diff = None;
    // Retry belongs to one session; never carry it into another.
    state.can_retry = false;
    state.phase = TurnPhase::Idle;
    request_session(state, &id);
}

pub fn delete_session(state: &mut State, id: String) {
    if let Some(bridge) = bridge(state) {
        bridge.request("session.delete", json!({ "id": id }));
    }
    state.sessions.retain(|session| session.id != id);
    if state.selected == id {
        state.selected = state.sessions.first().map(|s| s.id.clone()).unwrap_or_default();
        state.messages.clear();
        state.diff = None;
        state.can_retry = false;
        state.phase = TurnPhase::Idle;
        let selected = state.selected.clone();
        request_session(state, &selected);
    }
}

pub fn stop(state: &mut State) {
    if let Some(bridge) = bridge(state) {
        bridge.request("cancel", json!({ "id": state.selected.clone() }));
    }
    state.can_retry = false;
    state.status = "Stopping — waiting for the agent to confirm it is stopped.".into();
}

pub fn answer_approval(state: &mut State, index: usize, approved: bool, always: bool) {
    if let Some(approval) = state.approvals.get(index).cloned() {
        if let Some(bridge) = bridge(state) {
            bridge.respond(approval.wire_id, true, json!({ "approved": approved, "always": always }));
        }
        state.approvals.remove(index);
        state.busy = true;
        state.phase = TurnPhase::Running;
        state.can_retry = false;
        state.status = format!(
            "Turn resumed after your {} — active again.",
            if approved { "approval" } else { "denial" }
        );
    }
}

pub fn set_approval_mode(state: &mut State, mode: ApprovalMode) {
    let session_id = state.selected.clone();
    if session_id.is_empty() {
        return;
    }
    if let Some(session) = state.sessions.iter_mut().find(|s| s.id == session_id) {
        session.approval_mode = mode;
    }
    if let Some(bridge) = bridge(state) {
        bridge.request("session.setApproval", json!({ "sessionId": session_id, "mode": mode.wire() }));
    }
    state.status = format!("Approval · {} — {}", mode.label(), mode.detail());
}

pub fn cycle_approval_mode(state: &mut State) {
    let next = state.selected_mode().next();
    set_approval_mode(state, next);
}

pub fn set_provider(state: &mut State, provider: String) {
    let model = state.providers.iter().find(|p| p.id == provider)
        .map(|p| p.default_model.clone())
        .unwrap_or_default();
    if let Some(bridge) = bridge(state) {
        bridge.request("config.set", json!({ "provider": provider, "model": model }));
    }
    state.status = format!("Provider · {provider}");
}

pub fn set_model(state: &mut State, model: String) {
    if let Some(bridge) = bridge(state) {
        bridge.request("config.set", json!({ "model": model }));
    }
    state.status = format!("Model · {model}");
}

pub fn save_api_key(state: &mut State) {
    let key = state.api_key_edit.text.to_string();
    state.api_key_edit = TextEdit::new("");
    if let Some(bridge) = bridge(state) {
        bridge.request("config.set", json!({ "apiKey": key }));
    }
    state.status = if key.is_empty() { "API key cleared".into() } else { "API key stored locally".into() };
}

pub fn toggle_auto_approve(state: &mut State) {
    let next = !state.auto_approve;
    if let Some(bridge) = bridge(state) {
        bridge.request("config.set", json!({ "autoApprove": next }));
    }
    state.status = format!("Default approval · {}", if next { "Auto" } else { "Ask" });
}

pub fn toggle_theme(state: &mut State) {
    state.dark = !state.dark;
    theme::save_dark(state.dark);
    state.status = format!("Theme · {}", if state.dark { "Dark" } else { "Light" });
}

pub fn create_project(state: &mut State) {
    let name = state.new_project_edit.text.trim().to_owned();
    if name.is_empty() {
        return;
    }
    state.new_project_edit = TextEdit::new("");
    state.status = format!("Creating project folder · {name}");
    if let Some(bridge) = bridge(state) {
        bridge.request("workspace.create", json!({ "name": name }));
    }
}

/// Ask Rune for a native Save path, then let the agent ZIP the project to it.
pub fn request_project_export(state: &mut State, tx: &mut Tx, path: String, name: String) {
    let display_name = name.clone();
    let options = FileDialogOptions {
        title: format!("Export {name} as ZIP"),
        directory: Some(PathBuf::from(&state.maxx_home)),
        file_name: Some(format!("{name}.zip")),
        ..FileDialogOptions::default()
    }
    .filter("ZIP archive", &["zip"]);
    state.status = format!("Choose where to save {display_name}.zip…");

    tx.save_file(options, move |state: &mut State, result, _tx| match result {
        Ok(Some(output)) => {
            let destination = output.to_string_lossy().into_owned();
            state.status = format!("Exporting {display_name} to {destination}…");
            if let Some(bridge) = bridge(state) {
                bridge.request("workspace.export", json!({
                    "path": path,
                    "outputPath": destination,
                }));
            }
        }
        Ok(None) => state.status = "Export cancelled — nothing changed.".into(),
        Err(error) => {
            let message = format!("ZIP save dialog failed: {error}");
            push_diagnostic(state, &message);
            state.status = message;
        }
    });
}

/// Opening a delete gate is non-destructive; nothing is sent until the exact name is typed.
pub fn request_delete_project(state: &mut State, path: String) {
    let Some(project) = state.projects.iter().find(|p| p.path == path).cloned() else {
        return;
    };
    state.pending_delete = Some(project.clone());
    state.delete_confirm_edit = TextEdit::new("");
    state.status = format!(
        "Confirm deletion · type \"{}\" to delete this project folder.",
        project.name
    );
}

pub fn cancel_delete_project(state: &mut State) {
    state.pending_delete = None;
    state.delete_confirm_edit = TextEdit::new("");
    state.status = "Deletion cancelled — nothing changed.".into();
}

pub fn confirm_delete_project(state: &mut State) {
    let Some(project) = state.pending_delete.clone() else {
        return;
    };
    if state.delete_confirm_edit.text.trim() != project.name {
        state.status = format!("Type \"{}\" exactly to delete it.", project.name);
        return;
    }
    state.pending_delete = None;
    state.delete_confirm_edit = TextEdit::new("");
    state.status = format!("Deleting project folder · {}…", project.name);
    if let Some(bridge) = bridge(state) {
        bridge.request("workspace.delete", json!({
            "path": project.path,
            "confirm": project.name,
        }));
    }
}

pub fn select_project(state: &mut State, path: String) {
    if path.is_empty() || path == state.cwd {
        return;
    }
    state.cwd = path.clone();
    state.status = "Switching project…".into();
    if let Some(bridge) = bridge(state) {
        bridge.request("workspace.select", json!({ "path": path }));
    }
}

pub fn save_maxx_home(state: &mut State) {
    let home = state.maxx_home_edit.text.trim().to_owned();
    if home.is_empty() {
        return;
    }
    state.maxx_home_edit = TextEdit::new("");
    state.status = "Setting MAXX home…".into();
    if let Some(bridge) = bridge(state) {
        bridge.request("config.set", json!({ "maxxHome": home }));
    }
}

pub fn open_diff(state: &mut State, payload: &DiffPayload) {
    state.diff = Some(AppDiff::new(payload));
}

pub fn close_diff(state: &mut State) {
    state.diff = None;
}

fn now() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// Snapshot seed: a short conversation with a tool result.
pub fn seed_chat(state: &mut State) {
    state.busy = false;
    state.phase = TurnPhase::Idle;
    state.can_retry = false;
    state.status = "Ready · demo session".into();
    state.provider = "deepseek".into();
    state.model = "deepseek-chat".into();
    state.has_key = true;
    state.maxx_home = "~/runemaxx".into();
    state.cwd = "~/runemaxx/demo".into();
    state.projects = vec![
        ProjectInfo { name: "demo".into(), path: "~/runemaxx/demo".into() },
        ProjectInfo { name: "rune-lab".into(), path: "~/runemaxx/rune-lab".into() },
    ];
    state.sessions = vec![
        SessionMeta { id: "demo-1".into(), title: "Add retry jitter".into(), updated_at: 2, running: false, approval_mode: ApprovalMode::Ask, preview: "Done".into() },
        SessionMeta { id: "demo-2".into(), title: "Inspect auth flow".into(), updated_at: 1, running: false, approval_mode: ApprovalMode::Auto, preview: "Found it".into() },
    ];
    state.selected = "demo-1".into();
    state.messages = vec![
        ChatMessage { id: "u1".into(), role: Role::User, text: "Add jitter to the retry backoff in src/net/backoff.rs".into(), ..ChatMessage::new("u1".into(), Role::User) },
        ChatMessage { id: "a1".into(), role: Role::Assistant, text: "I’ll read the current backoff implementation first, then patch the delay calculation.\n\nThe change adds a small random component so clients that failed together do not retry in lockstep.".into(), ..ChatMessage::new("a1".into(), Role::Assistant) },
        ChatMessage { id: "t1".into(), role: Role::Tool, text: String::new(), streaming: false, name: "repo_read_file".into(), args: json!({"path":"src/net/backoff.rs"}), result: Some(json!({"bytes":412})), diff: None, error: None },
    ];
    state.draft = TextEdit::new("Looks good, run the tests");
}

/// Headless scene for the typed project-deletion gate.
pub fn seed_delete(state: &mut State) {
    seed_chat(state);
    state.pending_delete = state.projects.first().cloned();
    state.delete_confirm_edit = TextEdit::new("dem");
    state.status = "Confirm deletion · type \"demo\" to delete this project folder.".into();
}

pub fn seed_approval(state: &mut State) {
    seed_chat(state);
    state.approvals.push(Approval {
        wire_id: 1,
        id: "approval-1".into(),
        session_id: "demo-1".into(),
        tool: "repo_shell".into(),
        reason: "Dangerous shell command".into(),
        preview: "rm -rf build/cache".into(),
        dangerous: true,
    });
    state.busy = true;
    state.phase = TurnPhase::Waiting;
    state.status = "Waiting for your approval: repo.shell. The turn is paused, not running.".into();
    push_diagnostic(state, "Demo: destructive command requires confirmation");
}

pub fn seed_controls(state: &mut State) {
    seed_chat(state);
    state.show_settings = true;
    state.providers = vec![
        ProviderInfo { id: "deepseek".into(), label: "DeepSeek".into(), default_model: "deepseek-chat".into(), models: vec!["deepseek-chat".into(), "deepseek-reasoner".into()], needs_key: true },
        ProviderInfo { id: "openai".into(), label: "OpenAI".into(), default_model: "gpt-4o-mini".into(), models: vec!["gpt-4o-mini".into(), "gpt-4o".into()], needs_key: true },
        ProviderInfo { id: "ollama".into(), label: "Ollama".into(), default_model: "qwen2.5-coder".into(), models: vec!["qwen2.5-coder".into()], needs_key: false },
    ];
    state.status = "Controls · model, key, folder, approval".into();
}

pub fn seed_diff(state: &mut State) {
    seed_chat(state);
    state.diff = Some(AppDiff::new(&DiffPayload {
        path: "src/net/backoff.rs".into(),
        before: "fn backoff(attempt: u32) -> Duration {\n    Duration::from_millis(100 * 2u64.pow(attempt))\n}\n".into(),
        after: "fn backoff(attempt: u32) -> Duration {\n    let base = 100 * 2u64.pow(attempt);\n    let jitter = rand::thread_rng().gen_range(0..=base / 5);\n    Duration::from_millis(base + jitter)\n}\n".into(),
    }));
}
