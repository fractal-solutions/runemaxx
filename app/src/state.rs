use std::collections::{BTreeSet, HashMap};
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
    Full,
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
            ApprovalMode::Auto => "Auto-safe",
            ApprovalMode::Locked => "Review all",
            ApprovalMode::Full => "Allow all",
        }
    }

    pub fn detail(self) -> &'static str {
        match self {
            ApprovalMode::Ask => "Prompt before approval-gated actions",
            ApprovalMode::Auto => "Run safe actions automatically; risky actions still prompt",
            ApprovalMode::Locked => "Prompt before every action, including safe ones",
            ApprovalMode::Full => "Runs everything with no approval prompts. Unsafe.",
        }
    }

    /// Wire value must match the agent's lowercase enum, not the display label.
    pub fn wire(self) -> &'static str {
        match self {
            ApprovalMode::Ask => "ask",
            ApprovalMode::Auto => "auto",
            ApprovalMode::Locked => "locked",
            ApprovalMode::Full => "full",
        }
    }

    fn next(self) -> Self {
        match self {
            ApprovalMode::Ask => ApprovalMode::Auto,
            ApprovalMode::Auto => ApprovalMode::Locked,
            ApprovalMode::Locked => ApprovalMode::Full,
            ApprovalMode::Full => ApprovalMode::Ask,
        }
    }
}

#[derive(Clone)]
pub struct ChatMessage {
    pub id: String,
    pub role: Role,
    pub text: String,
    pub streaming: bool,
    /// Tool row is still executing; used to show a working state before the result arrives.
    pub running: bool,
    pub name: String,
    pub args: Value,
    pub result: Option<Value>,
    pub diff: Option<DiffPayload>,
    pub error: Option<String>,
    /// A MaxxUI surface attached to this transcript row.
    pub ui: Option<Value>,
}

impl ChatMessage {
    pub(crate) fn new(id: String, role: Role) -> Self {
        ChatMessage {
            id,
            role,
            text: String::new(),
            streaming: false,
            running: false,
            name: String::new(),
            args: Value::Null,
            result: None,
            diff: None,
            error: None,
            ui: None,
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

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimeoutSettings {
    #[serde(default = "default_llm_idle")]
    pub llm_idle_ms: u64,
    #[serde(default = "default_tool_timeout")]
    pub tool_default_ms: u64,
    #[serde(default = "default_approval_timeout")]
    pub approval_wait_ms: u64,
    #[serde(default = "default_web_timeout")]
    pub web_ms: u64,
    #[serde(default = "default_browser_timeout")]
    pub browser_ms: u64,
    #[serde(default = "default_mcp_timeout")]
    pub mcp_ms: u64,
    #[serde(default = "default_title_timeout")]
    pub title_ms: u64,
    #[serde(default)]
    pub tools: Value,
}

fn default_llm_idle() -> u64 { 1_800_000 }
fn default_tool_timeout() -> u64 { 120_000 }
fn default_approval_timeout() -> u64 { 300_000 }
fn default_web_timeout() -> u64 { 30_000 }
fn default_browser_timeout() -> u64 { 60_000 }
fn default_mcp_timeout() -> u64 { 60_000 }
fn default_title_timeout() -> u64 { 8_000 }

impl Default for TimeoutSettings {
    fn default() -> Self {
        TimeoutSettings {
            llm_idle_ms: default_llm_idle(),
            tool_default_ms: default_tool_timeout(),
            approval_wait_ms: default_approval_timeout(),
            web_ms: default_web_timeout(),
            browser_ms: default_browser_timeout(),
            mcp_ms: default_mcp_timeout(),
            title_ms: default_title_timeout(),
            tools: json!({}),
        }
    }
}

#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WebSearchSettings {
    #[serde(default = "default_web_provider")]
    pub provider: String,
    #[serde(default)]
    pub searxng_url: String,
    #[serde(default)]
    pub has_brave_api_key: bool,
}
fn default_web_provider() -> String { "auto".into() }

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServerInfo {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub env_ref_keys: Vec<String>,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub builtin: bool,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub tool_count: u64,
    #[serde(default)]
    pub error: String,
    #[serde(default)]
    pub loading: bool,
}

fn default_enabled() -> bool { true }

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessInfo {
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    #[allow(dead_code)]
    pub session_id: String,
    #[serde(default)]
    pub pid: u64,
    #[serde(default)]
    #[allow(dead_code)]
    pub started_at: u64,
    #[serde(default)]
    pub elapsed_ms: u64,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub exit_code: Option<i64>,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub tail: String,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    Model,
    Behavior,
    Timeouts,
    Web,
    Mcp,
}

impl SettingsTab {
    pub const ALL: [SettingsTab; 5] = [SettingsTab::Model, SettingsTab::Behavior, SettingsTab::Timeouts, SettingsTab::Web, SettingsTab::Mcp];
    pub fn label(self) -> &'static str {
        match self {
            SettingsTab::Model => "Model",
            SettingsTab::Behavior => "Behavior",
            SettingsTab::Timeouts => "Timeouts",
            SettingsTab::Web => "Web search",
            SettingsTab::Mcp => "MCP",
        }
    }
}

pub struct State {
    pub cwd: String,
    pub maxx_home: String,
    pub projects: Vec<ProjectInfo>,
    pub provider: String,
    pub model: String,
    pub has_key: bool,
    pub provider_has_key: std::collections::HashMap<String, bool>,
    pub auto_approve: bool,
    pub prefer_mcp_tools: bool,
    pub providers: Vec<ProviderInfo>,
    /// Model IDs fetched live from the active provider (overrides presets when non-empty).
    pub available_models: Vec<String>,
    pub models_loading: bool,
    pub models_error: String,
    pub custom_model_edit: TextEdit,
    pub sessions: Vec<SessionMeta>,
    pub selected: String,
    pub messages: Vec<ChatMessage>,
    pub approvals: Vec<Approval>,
    pub busy: bool,
    pub phase: TurnPhase,
    pub can_retry: bool,
    pub status: String,
    pub diagnostics: Vec<DiagnosticEntry>,
    pub show_diagnostics: bool,
    pub show_project_picker: bool,
    pub show_splash: bool,
    pub pending_session_get: Option<String>,
    pub draft: TextEdit,
    /// In-progress MaxxUI text fields, keyed by surface/revision/component.
    pub surface_edits: HashMap<String, TextEdit>,
    /// Locally selected MaxxUI tab, keyed by surface/component.
    pub surface_tabs: HashMap<String, String>,
    /// Local MaxxUI values for sliders, displays and keypads.
    pub surface_values: HashMap<String, String>,
    pub api_key_edit: TextEdit,
    pub key_saving: bool,
    pub new_project_edit: TextEdit,
    pub pending_delete: Option<ProjectInfo>,
    pub delete_confirm_edit: TextEdit,
    pub maxx_home_edit: TextEdit,
    pub process_command_edit: TextEdit,
    pub llm_idle_edit: TextEdit,
    pub tool_timeout_edit: TextEdit,
    pub approval_timeout_edit: TextEdit,
    pub web_timeout_edit: TextEdit,
    pub browser_timeout_edit: TextEdit,
    pub mcp_timeout_edit: TextEdit,
    pub title_timeout_edit: TextEdit,
    pub timeout_overrides_edit: TextEdit,
    pub web_search_provider: String,
    pub web_searxng_edit: TextEdit,
    pub web_brave_key_edit: TextEdit,
    pub web_has_brave_key: bool,
    pub mcp_name_edit: TextEdit,
    pub mcp_command_edit: TextEdit,
    pub mcp_args_edit: TextEdit,
    pub mcp_permissions_edit: TextEdit,
    pub mcp_env_refs_edit: TextEdit,
    pub diff: Option<AppDiff>,
    pub show_settings: bool,
    pub settings_tab: SettingsTab,
    pub confirm_full_mode: bool,
    pub show_processes: bool,
    pub show_ui_panel: bool,
    pub timeouts: TimeoutSettings,
    pub mcp_servers: Vec<McpServerInfo>,
    pub processes: Vec<ProcessInfo>,
    pub expanded_processes: BTreeSet<String>,
    pub expanded_tools: BTreeSet<String>,
    pub sidebar: PaneState,
    pub inspector: PaneState,
    pub bridge: Option<Bridge>,
    pub dark: bool,
    pub ui_scale: f32,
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
            provider_has_key: std::collections::HashMap::new(),
            auto_approve: false,
            prefer_mcp_tools: false,
            providers: Vec::new(),
            available_models: Vec::new(),
            models_loading: false,
            models_error: String::new(),
            custom_model_edit: TextEdit::new(""),
            sessions: Vec::new(),
            selected: String::new(),
            messages: Vec::new(),
            approvals: Vec::new(),
            busy: false,
            phase: TurnPhase::Idle,
            can_retry: false,
            status: "Connecting to runemaxx agent…".into(),
            diagnostics: Vec::new(),
            show_diagnostics: false,
            show_project_picker: true,
            show_splash: true,
            pending_session_get: None,
            draft: TextEdit::new(""),
            surface_edits: HashMap::new(),
            surface_tabs: HashMap::new(),
            surface_values: HashMap::new(),
            api_key_edit: TextEdit::new(""),
            key_saving: false,
            new_project_edit: TextEdit::new(""),
            pending_delete: None,
            delete_confirm_edit: TextEdit::new(""),
            maxx_home_edit: TextEdit::new(""),
            process_command_edit: TextEdit::new(""),
            llm_idle_edit: TextEdit::new("1800000"),
            tool_timeout_edit: TextEdit::new("120000"),
            approval_timeout_edit: TextEdit::new("300000"),
            web_timeout_edit: TextEdit::new("30000"),
            browser_timeout_edit: TextEdit::new("60000"),
            mcp_timeout_edit: TextEdit::new("60000"),
            title_timeout_edit: TextEdit::new("8000"),
            timeout_overrides_edit: TextEdit::new("{}"),
            web_search_provider: "auto".into(),
            web_searxng_edit: TextEdit::new(""),
            web_brave_key_edit: TextEdit::new(""),
            web_has_brave_key: false,
            mcp_name_edit: TextEdit::new(""),
            mcp_command_edit: TextEdit::new(""),
            mcp_args_edit: TextEdit::new(""),
            mcp_permissions_edit: TextEdit::new("network"),
            mcp_env_refs_edit: TextEdit::new(""),
            diff: None,
            show_settings: false,
            settings_tab: SettingsTab::Model,
            confirm_full_mode: false,
            show_processes: false,
            show_ui_panel: false,
            timeouts: TimeoutSettings::default(),
            mcp_servers: Vec::new(),
            processes: Vec::new(),
            expanded_processes: BTreeSet::new(),
            expanded_tools: BTreeSet::new(),
            sidebar: PaneState::new(248.0).range(180.0, 420.0),
            inspector: PaneState::new(420.0).range(260.0, 1100.0),
            bridge: None,
            dark: theme::load_dark(),
            ui_scale: theme::load_ui_scale(),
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

#[derive(Clone, Debug)]
pub struct DiagnosticEntry {
    pub ts: String,
    pub message: String,
}

fn now_ts() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let day = secs % 86_400;
    let h = day / 3_600;
    let m = (day % 3_600) / 60;
    let s = day % 60;
    format!("{h:02}:{m:02}:{s:02} UTC")
}

pub fn push_diagnostic(state: &mut State, message: impl Into<String>) {
    let message = message.into().trim().to_owned();
    if message.is_empty() {
        return;
    }
    state.diagnostics.push(DiagnosticEntry { ts: now_ts(), message });
    if state.diagnostics.len() > 200 {
        state.diagnostics.remove(0);
    }
    state.show_diagnostics = true;
}

pub fn clear_diagnostics(state: &mut State) {
    state.diagnostics.clear();
    state.status = "Diagnostics cleared".into();
}

pub fn toggle_diagnostics(state: &mut State) {
    state.show_diagnostics = !state.show_diagnostics;
}

pub fn diagnostics_text(state: &State) -> String {
    state.diagnostics.iter()
        .map(|d| format!("[{}] {}", d.ts, d.message))
        .collect::<Vec<_>>()
        .join("\n")
}

fn upsert_session(sessions: &mut Vec<SessionMeta>, value: &Value) {
    let Ok(meta) = serde_json::from_value::<SessionMeta>(value.clone()) else { return };
    if let Some(existing) = sessions.iter_mut().find(|s| s.id == meta.id) {
        *existing = meta;
    } else {
        sessions.push(meta);
    }
}

fn upsert_process(processes: &mut Vec<ProcessInfo>, value: &Value) {
    let Ok(info) = serde_json::from_value::<ProcessInfo>(value.clone()) else { return };
    if let Some(existing) = processes.iter_mut().find(|process| process.id == info.id) {
        *existing = info;
    } else {
        processes.push(info);
    }
}

fn process_relevant(state: &State, params: &Value) -> bool {
    let session = params.get("process")
        .and_then(|process| process.get("sessionId"))
        .and_then(Value::as_str)
        .or_else(|| params.get("sessionId").and_then(Value::as_str));
    session.map_or(true, |id| id.is_empty() || id == state.selected)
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

fn fill_if_empty(edit: &mut TextEdit, value: String) {
    if edit.text.trim().is_empty() {
        *edit = TextEdit::new(&value);
    }
}

fn apply_timeout_edits(state: &mut State, timeouts: &TimeoutSettings) {
    fill_if_empty(&mut state.llm_idle_edit, timeouts.llm_idle_ms.to_string());
    fill_if_empty(&mut state.tool_timeout_edit, timeouts.tool_default_ms.to_string());
    fill_if_empty(&mut state.approval_timeout_edit, timeouts.approval_wait_ms.to_string());
    fill_if_empty(&mut state.web_timeout_edit, timeouts.web_ms.to_string());
    fill_if_empty(&mut state.browser_timeout_edit, timeouts.browser_ms.to_string());
    fill_if_empty(&mut state.mcp_timeout_edit, timeouts.mcp_ms.to_string());
    fill_if_empty(&mut state.title_timeout_edit, timeouts.title_ms.to_string());
    if state.timeout_overrides_edit.text.trim().is_empty() {
        state.timeout_overrides_edit = TextEdit::new(&timeouts.tools.to_string());
    }
}

fn apply_config(state: &mut State, value: &Value) {
    if let Some(provider) = value.get("provider").and_then(Value::as_str) {
        if state.provider != provider {
            state.available_models.clear();
            state.models_loading = false;
            state.models_error.clear();
        }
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
    if let Some(map) = value.get("providerHasKey").and_then(Value::as_object) {
        state.provider_has_key.clear();
        for (k, v) in map {
            if let Some(b) = v.as_bool() {
                state.provider_has_key.insert(k.clone(), b);
            }
        }
    }
    if let Some(auto) = value.get("autoApprove").and_then(Value::as_bool) {
        state.auto_approve = auto;
    }
    if let Some(prefer) = value.get("preferMcpTools").and_then(Value::as_bool) {
        state.prefer_mcp_tools = prefer;
    }
    if let Some(timeouts) = value.get("timeouts").and_then(Value::as_object) {
        if let Ok(parsed) = serde_json::from_value::<TimeoutSettings>(Value::Object(timeouts.clone())) {
            state.timeouts = parsed;
            let snapshot = state.timeouts.clone();
            apply_timeout_edits(state, &snapshot);
        }
    }
    if let Some(servers) = value.get("mcpServers").and_then(Value::as_array) {
        let old: std::collections::BTreeMap<String, McpServerInfo> = state.mcp_servers.iter()
            .map(|s| (s.id.to_lowercase(), s.clone()))
            .collect();
        state.mcp_servers = servers.iter()
            .filter_map(|server| serde_json::from_value::<McpServerInfo>(server.clone()).ok())
            .map(|mut server| {
                if let Some(prev) = old.get(&server.id.to_lowercase()) {
                    if server.status.is_empty() { server.status = prev.status.clone(); }
                    if server.error.is_empty() { server.error = prev.error.clone(); }
                    if server.tool_count == 0 { server.tool_count = prev.tool_count; }
                    if prev.loading && server.status.is_empty() { server.loading = true; }
                }
                if server.status.is_empty() {
                    server.status = if server.enabled { "unknown".into() } else { "disabled".into() };
                }
                server
            })
            .collect();
    }
    if let Some(web) = value.get("web").and_then(Value::as_object) {
        if let Some(provider) = web.get("provider").and_then(Value::as_str) {
            state.web_search_provider = provider.to_owned();
        }
        if let Some(url) = web.get("searxngUrl").and_then(Value::as_str) {
            fill_if_empty(&mut state.web_searxng_edit, url.to_owned());
        }
        if let Some(has) = web.get("hasBraveApiKey").and_then(Value::as_bool) {
            state.web_has_brave_key = has;
        }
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
    message.running = bool_value(value, "running");
    message.name = text(value, "name");
    message.args = value.get("args").cloned().unwrap_or(Value::Null);
    message.result = value.get("result").cloned();
    message.error = value.get("error").and_then(Value::as_str).map(str::to_owned);
    message.ui = value.get("ui").cloned().filter(|ui| !ui.is_null());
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
        "turn.steer" if relevant_event(state, params) => {
            let steer_text = text(params, "text");
            let already = state.messages.iter().rev().find(|m| m.role == Role::User).map(|m| m.text.as_str()) == Some(steer_text.as_str());
            if !already && !steer_text.is_empty() {
                state.messages.push(ChatMessage {
                    id: format!("steer-{}", now()),
                    role: Role::User,
                    text: steer_text,
                    ..ChatMessage::new(String::new(), Role::User)
                });
            }
            state.status = "Steer received — agent will pick it up between steps.".into();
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
            message.running = true;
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
                message.running = false;
            }
            if let Some(error) = params.get("error").and_then(Value::as_str) {
                push_diagnostic(state, format!("{}: {}", tool_label(&text(params, "name")), error));
            }
            if let Some(payload) = diff {
                state.diff = Some(AppDiff::new(&payload));
                state.status = format!("Changed {}", payload.path);
            }
        }
        "ui.message" if relevant_event(state, params) => {
            // Apply in-place updates without replacing the transcript. A full
            // session.get would stick the viewport back to the bottom and hide a
            // surface the user is interacting with.
            if !apply_ui_message(state, params) {
                let session_id = {
                    let from_event = text(params, "sessionId");
                    if from_event.is_empty() { state.selected.clone() } else { from_event }
                };
                request_session(state, &session_id);
            }
        }
        "turn.end" if relevant_event(state, params) => {
            // A finished turn cannot still have a running tool; clear stale spinners.
            for message in state.messages.iter_mut().filter(|m| m.role == Role::Tool) {
                message.running = false;
            }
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
        "approval.expired" => {
            let id = text(params, "id");
            let before = state.approvals.len();
            state.approvals.retain(|approval| approval.id != id);
            if state.approvals.len() != before {
                push_diagnostic(state, format!("Approval timed out for {id}; the action was not taken."));
                state.busy = true;
                state.phase = TurnPhase::Running;
                state.status = "Approval timed out — the turn stopped that action.".into();
            }
        }
        "process.started" | "process.output" | "process.port_opened" | "process.exited" | "process.removed" if process_relevant(state, params) => {
            if method == "process.removed" {
                let id = params.get("process").and_then(|p| p.get("id")).and_then(Value::as_str).unwrap_or("");
                if !id.is_empty() {
                    state.processes.retain(|p| p.id != id);
                }
                state.status = "Process removed from list.".into();
            } else {
                if let Some(process) = params.get("process") {
                    upsert_process(&mut state.processes, process);
                }
                match method {
                    "process.started" => {
                        state.show_processes = true;
                        state.status = "Background process started — open Processes to tail or stop it.".into();
                    }
                    "process.port_opened" => {
                        let url = params.get("process").and_then(|p| p.get("url")).and_then(Value::as_str).unwrap_or("");
                        state.status = format!("Server may be listening at {url} — open Processes to stop it.");
                    }
                    "process.exited" => {
                        let code = params.get("exitCode").and_then(Value::as_i64).unwrap_or(0);
                        state.status = format!("Background process exited with code {code}. Logs remain in Processes.");
                    }
                    _ => {}
                }
            }
        }
        "mcp.status" => {
            let server = text(params, "serverId");
            let ok = bool_value(params, "ok");
            let count = params.get("toolCount").and_then(Value::as_u64).unwrap_or(0);
            let error = text(params, "error");
            let enabled = params.get("enabled").and_then(Value::as_bool);
            if let Some(info) = state.mcp_servers.iter_mut().find(|s| s.id.eq_ignore_ascii_case(&server)) {
                if let Some(v) = enabled { info.enabled = v; }
                info.loading = false;
                info.tool_count = count;
                info.error = error.clone();
                info.status = if !info.enabled { "disabled".into() } else if ok { "connected".into() } else { "error".into() };
            }
            if enabled == Some(false) {
                // disabled: no noisy status line
            } else if ok {
                state.status = format!("MCP {server} connected · {count} tools loaded");
            } else {
                push_diagnostic(state, format!("MCP {server} failed: {error}"));
                state.status = format!("MCP {server} failed — see diagnostics");
            }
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

fn message_surface_id(message: &ChatMessage) -> Option<&str> {
    message.ui.as_ref()?.get("surfaceId")?.as_str()
}

fn ui_surface_id(params: &Value) -> Option<String> {
    for key in ["createSurface", "updateComponents", "updateDataModel", "deleteSurface"] {
        if let Some(id) = params.get(key).and_then(|body| body.get("surfaceId")).and_then(Value::as_str) {
            return Some(id.to_owned());
        }
    }
    None
}

fn set_pointer(root: &mut Value, path: &str, value: Value) {
    if path.is_empty() || path == "/" {
        *root = value;
        return;
    }
    if let Some(slot) = root.pointer_mut(path) {
        *slot = value;
        return;
    }
    if !root.is_object() {
        *root = json!({});
    }
    let segments: Vec<String> = path.trim_start_matches('/').split('/')
        .map(|segment| segment.replace("~1", "/").replace("~0", "~"))
        .collect();
    let mut cursor = root;
    for (index, segment) in segments.iter().enumerate() {
        let last = index + 1 == segments.len();
        if !cursor.is_object() {
            *cursor = json!({});
        }
        let object = cursor.as_object_mut().expect("object");
        if last {
            object.insert(segment.clone(), value);
            return;
        }
        cursor = object.entry(segment.clone()).or_insert_with(|| json!({}));
    }
}

/// Apply updateComponents/updateDataModel/deleteSurface to the visible surface.
/// Returns false when the event needs a full session refresh (a new surface).
fn apply_ui_message(state: &mut State, params: &Value) -> bool {
    let Some(surface_id) = ui_surface_id(params) else { return false };
    if params.get("createSurface").is_some() {
        return false;
    }
    if params.get("deleteSurface").is_some() {
        state.messages.retain(|message| message_surface_id(message) != Some(surface_id.as_str()));
        let prefix = format!("{surface_id}:");
        state.surface_edits.retain(|key, _| !key.starts_with(&prefix));
        state.surface_tabs.retain(|key, _| !key.starts_with(&prefix));
        state.surface_values.retain(|key, _| !key.starts_with(&prefix));
        state.status = "Interactive result closed".into();
        return true;
    }
    let Some(message) = state.messages.iter_mut()
        .rev()
        .find(|message| message_surface_id(message) == Some(surface_id.as_str()))
    else {
        return false;
    };
    let Some(ui) = message.ui.as_mut() else { return false };

    if let Some(update) = params.get("updateComponents") {
        if let Some(components) = update.get("components").cloned() {
            if let Some(object) = ui.as_object_mut() {
                object.insert("components".into(), components);
            }
        }
        state.surface_edits.clear();
        state.status = "Interactive result updated".into();
    } else if let Some(update) = params.get("updateDataModel") {
        if let Some(data) = update.get("data").cloned() {
            if let Some(object) = ui.as_object_mut() {
                object.insert("data".into(), data);
            }
        } else if let Some(path) = update.get("path").and_then(Value::as_str) {
            if let Some(value) = update.get("value").cloned() {
                if let Some(data) = ui.get_mut("data") {
                    set_pointer(data, path, value);
                }
            }
        }
        state.surface_edits.clear();
        state.status = "Interactive result updated".into();
    } else {
        return false;
    }

    let revision = ui.get("revision").and_then(Value::as_u64).unwrap_or(0) + 1;
    if let Some(object) = ui.as_object_mut() {
        object.insert("revision".into(), json!(revision));
    }
    true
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
            if let Some(config) = result.get("config") {
                apply_config(state, config);
            }
            apply_workspace(state, result);
            state.show_splash = false;
            let mock = result.get("config").and_then(|c| c.get("mock")).and_then(Value::as_bool)
                .or_else(|| result.get("mock").and_then(Value::as_bool))
                .unwrap_or(false);
            state.status = if mock {
                "Mock mode · set a provider API key in Controls for real responses".into()
            } else {
                "Ready · runemaxx agent connected".into()
            };
        }
        "mcp.list" => {
            if let Some(servers) = result.get("servers").and_then(Value::as_array) {
                for server in servers {
                    let server_id = server.get("serverId").and_then(Value::as_str).unwrap_or_default().to_string();
                    let ok = server.get("ok").and_then(Value::as_bool).unwrap_or(false);
                    let tool_count = server.get("toolCount").and_then(Value::as_u64).unwrap_or(0);
                    let error = server.get("error").and_then(Value::as_str).unwrap_or_default().to_string();
                    let enabled = server.get("enabled").and_then(Value::as_bool);
                    if let Some(info) = state.mcp_servers.iter_mut().find(|s| s.id.eq_ignore_ascii_case(&server_id)) {
                        if let Some(enabled) = enabled { info.enabled = enabled; }
                        info.loading = false;
                        info.tool_count = tool_count;
                        info.error = error;
                        info.status = if !info.enabled { "disabled".into() } else if ok { "connected".into() } else { "error".into() };
                    }
                }
            }
        }
        "config.set" => {
            let config = result.get("config").unwrap_or(result);
            let mock = config.get("mock").and_then(Value::as_bool).unwrap_or(false);
            let was_key_save = state.key_saving;
            state.key_saving = false;
            apply_workspace(state, config);
            state.status = if was_key_save {
                if state.has_key { "API key saved".into() } else { "API key cleared".into() }
            } else if mock {
                "Configuration updated · mock mode active".into()
            } else {
                "Configuration updated".into()
            };
        }
        "workspace.list" | "workspace.create" | "workspace.select" | "workspace.delete" => {
            apply_workspace(state, result);
            if matches!(method, "workspace.create" | "workspace.select") {
                state.show_project_picker = false;
            }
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
        "models.list" => {
            state.models_loading = false;
            if let Some(error) = result.get("error").and_then(Value::as_str) {
                state.models_error = error.to_string();
                state.status = format!("Could not load models: {error}");
            } else {
                state.available_models = result.get("models").and_then(Value::as_array)
                    .map(|models| models.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                    .unwrap_or_default();
                if state.available_models.is_empty() {
                    state.models_error = "The provider returned no models.".into();
                    state.status = "The provider returned no models.".into();
                } else {
                    state.status = format!("{} models available", state.available_models.len());
                }
            }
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
        "process.list" => {
            if let Some(list) = result.get("processes").and_then(Value::as_array) {
                state.processes = list.iter()
                    .filter_map(|process| serde_json::from_value::<ProcessInfo>(process.clone()).ok())
                    .collect();
            }
            state.status = format!("Processes synced · {} tracked", state.processes.len());
        }
        "process.start" | "process.stop" | "process.restart" => {
            upsert_process(&mut state.processes, result);
            state.show_processes = true;
            state.status = match method {
                "process.start" => format!("Background process started · PID {}", text(result, "pid")),
                "process.stop" => "Background process stopped. Logs remain available.".into(),
                _ => "Background process restarted.".into(),
            };
        }
        "process.logs" => {
            let tail = text(result, "tail");
            if let Some(process) = state.processes.iter_mut().find(|process| process.id == text(result, "id")) {
                process.tail = tail;
            }
            state.status = "Process logs refreshed".into();
        }
        _ => {}
    }
}

fn bridge(state: &mut State) -> Option<Bridge> {
    state.bridge.clone()
}

/// Send a validated `ui.action` to the agent. The agent either starts a turn or
/// queues the action as a steer while the current turn is running.
pub fn send_ui_action(state: &mut State, action: Value) {
    let session_id = state.selected.clone();
    if !state.busy {
        let name = action.get("name").and_then(Value::as_str).unwrap_or("action");
        let fallback = format!("UI action: {}", name.replace('_', " "));
        let text = action.get("userMessage").and_then(Value::as_str).map(str::to_owned).unwrap_or(fallback);
        state.messages.push(ChatMessage {
            id: format!("ui-action-{}", now()),
            role: Role::User,
            text,
            ..ChatMessage::new(String::new(), Role::User)
        });
        state.busy = true;
        state.phase = TurnPhase::Running;
        state.can_retry = false;
        state.status = "UI action sent — agent is responding.".into();
    } else {
        state.status = "UI action queued — agent will pick it up between steps.".into();
    }
    if let Some(bridge) = bridge(state) {
        bridge.request(
            "ui.action",
            json!({ "version": "1.0", "sessionId": session_id, "action": action }),
        );
    }
}

pub fn send_prompt(state: &mut State, _tx: &mut Tx) {
    let body = state.draft.text.trim().to_owned();
    if body.is_empty() {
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
    if state.busy {
        state.status = "Steer sent — agent will pick it up between steps.".into();
    } else {
        state.busy = true;
        state.phase = TurnPhase::Running;
        state.can_retry = false;
        state.status = "Turn accepted — running now.".into();
    }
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
    state.surface_edits.clear();
    state.surface_tabs.clear();
    state.surface_values.clear();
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
        state.surface_edits.clear();
        state.surface_tabs.clear();
        state.surface_values.clear();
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
    if mode == ApprovalMode::Full && !state.confirm_full_mode {
        state.confirm_full_mode = true;
        state.status = "Allow all is unsafe: runs every action, including destructive commands, with no approval. Click Allow all again to confirm.".into();
        push_diagnostic(state, "Approval mode warning: Allow all disables approval prompts for all actions, including destructive commands.");
        return;
    }
    if mode != ApprovalMode::Full {
        state.confirm_full_mode = false;
    }
    let session_id = state.selected.clone();
    if session_id.is_empty() {
        state.confirm_full_mode = false;
        return;
    }
    if let Some(session) = state.sessions.iter_mut().find(|s| s.id == session_id) {
        session.approval_mode = mode;
    }
    if let Some(bridge) = bridge(state) {
        bridge.request("session.setApproval", json!({ "sessionId": session_id, "mode": mode.wire() }));
    }
    state.confirm_full_mode = false;
    state.status = format!("Approval: {} - {}", mode.label(), mode.detail());
}
pub fn set_provider(state: &mut State, provider: String) {
    state.available_models.clear();
    state.models_loading = false;
    state.models_error.clear();
    let model = state.providers.iter().find(|p| p.id == provider)
        .map(|p| p.default_model.clone())
        .unwrap_or_default();
    if let Some(bridge) = bridge(state) {
        bridge.request("config.set", json!({ "provider": provider, "model": model }));
    }
    state.status = format!("Provider · {provider}");
}

pub fn set_model(state: &mut State, model: String) {
    state.model = model.clone();
    state.models_error.clear();
    if let Some(bridge) = bridge(state) {
        bridge.request("config.set", json!({ "model": model }));
    }
    state.status = format!("Model · {model}");
}

/// Fetch the active provider's live model catalog.
pub fn refresh_models(state: &mut State) {
    state.models_loading = true;
    state.models_error.clear();
    if let Some(bridge) = bridge(state) {
        bridge.request("models.list", json!({}));
    }
    state.status = "Loading models from the provider...".into();
}

/// Apply an arbitrary model ID (providers ship new models faster than presets).
pub fn apply_custom_model(state: &mut State) {
    let model = state.custom_model_edit.text.trim().to_string();
    if model.is_empty() {
        state.status = "Enter a model ID first.".into();
        return;
    }
    state.custom_model_edit = TextEdit::new("");
    set_model(state, model);
}

pub fn save_api_key(state: &mut State) {
    let key = state.api_key_edit.text.to_string();
    state.api_key_edit = TextEdit::new("");
    state.key_saving = true;
    if let Some(bridge) = bridge(state) {
        bridge.request("config.set", json!({ "apiKey": key }));
    }
    state.status = if key.is_empty() { "Clearing API key…".into() } else { "Saving API key…".into() };
}

pub fn toggle_auto_approve(state: &mut State) {
    let next = !state.auto_approve;
    if let Some(bridge) = bridge(state) {
        bridge.request("config.set", json!({ "autoApprove": next }));
    }
    state.status = format!("Default approval · {}", if next { "Auto" } else { "Ask" });
}

pub fn toggle_prefer_mcp_tools(state: &mut State) {
    let next = !state.prefer_mcp_tools;
    state.prefer_mcp_tools = next;
    if let Some(bridge) = bridge(state) {
        bridge.request("config.set", json!({ "preferMcpTools": next }));
    }
    state.status = if next {
        "Nexus mode · ON — preferring active MCP tools when equivalent".into()
    } else {
        "Nexus mode · OFF — using built-in tools by default".into()
    };
}

pub fn toggle_theme(state: &mut State) {
    state.dark = !state.dark;
    theme::save_dark(state.dark);
    state.status = format!("Theme · {}", if state.dark { "Dark" } else { "Light" });
}

pub fn set_ui_scale(state: &mut State, scale: f32) {
    let scale = (scale.clamp(0.85, 1.35) * 100.0).round() / 100.0;
    if (state.ui_scale - scale).abs() < f32::EPSILON {
        return;
    }
    state.ui_scale = scale;
    theme::save_ui_scale(scale);
    state.status = format!("UI scale · {}%", (scale * 100.0).round() as i32);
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

fn parse_ms(state: &mut State, value: &str, label: &str) -> Option<u64> {
    let (min, max) = match label {
        "LLM idle" => (10_000, 3_600_000),
        "Title" => (1_000, 60_000),
        _ => (1_000, 3_600_000),
    };
    match value.trim().parse::<u64>() {
        Ok(ms) if ms >= min && ms <= max => Some(ms),
        _ => {
            let message = format!(
                "{label} must be between {min} and {max} ms. Values are clamped by the agent too."
            );
            push_diagnostic(state, &message);
            state.status = message;
            None
        }
    }
}

pub fn save_timeouts(state: &mut State) {
    let fields = [
        ("LLM idle", state.llm_idle_edit.text.clone()),
        ("Tool default", state.tool_timeout_edit.text.clone()),
        ("Approval wait", state.approval_timeout_edit.text.clone()),
        ("Web", state.web_timeout_edit.text.clone()),
        ("Browser", state.browser_timeout_edit.text.clone()),
        ("MCP", state.mcp_timeout_edit.text.clone()),
        ("Title", state.title_timeout_edit.text.clone()),
    ];
    let mut values = Vec::with_capacity(fields.len());
    for (label, value) in &fields {
        let Some(ms) = parse_ms(state, value, label) else { return };
        values.push(ms);
    }
    let [llm_idle, tool_default, approval_wait, web, browser, mcp, title] = [values[0], values[1], values[2], values[3], values[4], values[5], values[6]];
    let overrides = state.timeout_overrides_edit.text.clone();
    let tools: Value = match serde_json::from_str::<Value>(&overrides) {
        Ok(value) if value.is_object() => value,
        _ => {
            push_diagnostic(state, "Per-tool overrides must be a JSON object such as {\"repo_shell\":300000}.");
            state.status = "Per-tool overrides must be a JSON object.".into();
            return;
        }
    };
    state.status = "Saving timeout settings…".into();
    if let Some(bridge) = bridge(state) {
        bridge.request("config.set", json!({
            "timeouts": {
                "llmIdleMs": llm_idle,
                "toolDefaultMs": tool_default,
                "approvalWaitMs": approval_wait,
                "webMs": web,
                "browserMs": browser,
                "mcpMs": mcp,
                "titleMs": title,
                "tools": tools,
            }
        }));
    }
}

pub fn save_web_search(state: &mut State) {
    let searxng_url = state.web_searxng_edit.text.trim().to_owned();
    let brave_key = state.web_brave_key_edit.text.trim().to_owned();
    let mut web = json!({
        "provider": state.web_search_provider,
        "searxngUrl": searxng_url,
    });
    if !brave_key.is_empty() {
        web["braveApiKey"] = Value::String(brave_key);
    }
    state.status = "Saving web search settings…".into();
    if let Some(bridge) = bridge(state) {
        bridge.request("config.set", json!({ "web": web }));
    }
    state.web_brave_key_edit = TextEdit::new("");
}

pub fn cycle_web_search_provider(state: &mut State) {
    let order = ["auto", "duckduckgo", "duckduckgo-lite", "duckduckgo-instant", "mojeek", "wikipedia", "searxng", "brave"];
    let idx = order.iter().position(|p| *p == state.web_search_provider).unwrap_or(0);
    state.web_search_provider = order[(idx + 1) % order.len()].to_string();
    save_web_search(state);
}

pub fn save_mcp_server(state: &mut State) {
    let id = state.mcp_name_edit.text.trim().to_owned();
    let command = state.mcp_command_edit.text.trim().to_owned();
    if id.is_empty() || command.is_empty() {
        state.status = "MCP server needs a name and command.".into();
        return;
    }
    if state.mcp_servers.iter().any(|server| server.id.eq_ignore_ascii_case(&id)) {
        state.status = format!("MCP server '{id}' already exists.").into();
        return;
    }
    let args: Vec<String> = state.mcp_args_edit.text.split_whitespace().map(str::to_owned).collect();
    let permissions: Vec<String> = state.mcp_permissions_edit.text.split(',')
        .map(|scope| scope.trim().to_owned())
        .filter(|scope| !scope.is_empty())
        .collect();
    let mut env_refs = serde_json::Map::new();
    for part in state.mcp_env_refs_edit.text.split(',') {
        let part = part.trim();
        if part.is_empty() { continue; }
        if let Some((k, v)) = part.split_once('=') {
            let k = k.trim();
            let v = v.trim();
            if !k.is_empty() { env_refs.insert(k.to_owned(), Value::String(if v.is_empty() { k.to_owned() } else { v.to_owned() })); }
        } else {
            env_refs.insert(part.to_owned(), Value::String(part.to_owned()));
        }
    }
    let mut servers: Vec<Value> = state.mcp_servers.iter().map(|server| json!({
        "id": server.id,
        "name": server.name,
        "description": server.description,
        "command": server.command,
        "args": server.args,
        "cwd": server.cwd,
        "permissions": server.permissions,
        "enabled": server.enabled,
        "builtin": server.builtin,
    })).collect();
    let env_ref_keys: Vec<String> = env_refs.keys().cloned().collect();
    servers.push(json!({
        "id": id,
        "name": id,
        "command": command,
        "args": args.clone(),
        "cwd": "",
        "permissions": permissions.clone(),
        "envRefs": Value::Object(env_refs),
        "enabled": true,
        "builtin": false,
    }));
    state.mcp_servers.push(McpServerInfo {
        id: id.clone(),
        name: id.clone(),
        description: String::new(),
        command: command.clone(),
        args,
        cwd: String::new(),
        permissions,
        env_ref_keys,
        enabled: true,
        builtin: false,
        status: "connecting".into(),
        tool_count: 0,
        error: String::new(),
        loading: true,
    });
    state.mcp_name_edit = TextEdit::new("");
    state.mcp_command_edit = TextEdit::new("");
    state.mcp_args_edit = TextEdit::new("");
    state.mcp_permissions_edit = TextEdit::new("network");
    state.mcp_env_refs_edit = TextEdit::new("");
    state.status = format!("Adding MCP server {id}…");
    if let Some(bridge) = bridge(state) {
        bridge.request("config.set", json!({ "mcpServers": servers }));
    }
}

fn send_mcp_servers(state: &mut State, servers: Vec<Value>) {
    state.status = "Updating MCP servers…".into();
    if let Some(bridge) = bridge(state) {
        bridge.request("config.set", json!({ "mcpServers": servers }));
    }
}

pub fn remove_mcp_server(state: &mut State, id: String) {
    let servers = state.mcp_servers.iter()
        .filter(|server| server.id != id)
        .map(|server| json!({
            "id": server.id,
            "command": server.command,
            "args": server.args,
            "cwd": server.cwd,
            "permissions": server.permissions,
            "enabled": server.enabled,
        }))
        .collect();
    send_mcp_servers(state, servers);
}

pub fn toggle_mcp_server(state: &mut State, id: String) {
    for server in &mut state.mcp_servers {
        if server.id == id {
            let next_enabled = !server.enabled;
            server.enabled = next_enabled;
            server.loading = next_enabled;
            server.status = if next_enabled { "connecting".into() } else { "disabled".into() };
            if !next_enabled { server.error.clear(); server.tool_count = 0; }
        }
    }
    let servers = state.mcp_servers.iter()
        .map(|server| json!({
            "id": server.id,
            "name": server.name,
            "description": server.description,
            "command": server.command,
            "args": server.args,
            "cwd": server.cwd,
            "permissions": server.permissions,
            "enabled": server.enabled,
            "builtin": server.builtin,
        }))
        .collect();
    send_mcp_servers(state, servers);
}

pub fn refresh_processes(state: &mut State) {
    let session_id = state.selected.clone();
    if let Some(bridge) = bridge(state) {
        bridge.request("process.list", json!({ "sessionId": session_id }));
    }
}

pub fn refresh_process_logs(state: &mut State, id: String) {
    state.status = "Refreshing process logs…".into();
    if let Some(bridge) = bridge(state) {
        bridge.request("process.logs", json!({ "processId": id, "lines": 200 }));
    }
}

pub fn start_process(state: &mut State) {
    let command = state.process_command_edit.text.trim().to_owned();
    if command.is_empty() {
        return;
    }
    state.process_command_edit = TextEdit::new("");
    state.show_processes = true;
    state.status = "Starting background process…".into();
    let session_id = state.selected.clone();
    if let Some(bridge) = bridge(state) {
        bridge.request("process.start", json!({
            "command": command,
            "cwd": ".",
            "sessionId": session_id,
        }));
    }
}

pub fn stop_process(state: &mut State, id: String) {
    state.status = "Stopping background process…".into();
    if let Some(bridge) = bridge(state) {
        bridge.request("process.stop", json!({ "processId": id }));
    }
}

pub fn restart_process(state: &mut State, id: String) {
    state.status = "Restarting background process…".into();
    if let Some(bridge) = bridge(state) {
        bridge.request("process.restart", json!({ "processId": id }));
    }
}

pub fn remove_process(state: &mut State, id: String) {
    state.status = "Removing process…".into();
    if let Some(bridge) = bridge(state) {
        bridge.request("process.remove", json!({ "processId": id }));
    }
}

pub fn toggle_process_expanded(state: &mut State, id: String) {
    if !state.expanded_processes.insert(id.clone()) {
        state.expanded_processes.remove(&id);
    }
}

pub fn toggle_tool_expanded(state: &mut State, id: String) {
    if !state.expanded_tools.insert(id.clone()) {
        state.expanded_tools.remove(&id);
    }
}

pub fn copy_process_logs(state: &mut State, tx: &mut Tx, id: String) {
    let tail = state.processes.iter().find(|process| process.id == id)
        .map(|process| process.tail.clone())
        .unwrap_or_default();
    tx.copy(tail);
    state.status = "Process logs copied".into();
}

pub fn toggle_ui_panel(state: &mut State) {
    state.show_ui_panel = !state.show_ui_panel;
    if state.show_ui_panel {
        state.show_processes = false;
    }
}

pub fn open_diff(state: &mut State, payload: &DiffPayload) {
    state.diff = Some(AppDiff::new(payload));
    state.show_ui_panel = false;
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
        ChatMessage { id: "t1".into(), role: Role::Tool, text: String::new(), streaming: false, running: false, name: "repo_read_file".into(), args: json!({"path":"src/net/backoff.rs"}), result: Some(json!({"bytes":412})), diff: None, error: None, ui: None },
    ];
    state.draft = TextEdit::new("Looks good, run the tests");
}

/// Snapshot scene for the MaxxUI renderer and interaction path.
pub fn seed_ui(state: &mut State) {
    seed_chat(state);
    state.show_splash = false;
    state.show_project_picker = false;
    state.status = "Verification dashboard · MaxxUI".into();
    state.messages.push(ChatMessage {
        id: "ui-demo".into(),
        role: Role::Assistant,
        text: "I collected the checks that matter for this change.".into(),
        ui: Some(json!({
            "surfaceId": "ui-demo",
            "catalogId": "maxx://catalogs/maxxui/v1/catalog.json",
            "title": "Verification dashboard",
            "revision": 3,
            "components": [
                { "id": "root", "component": "Card", "child": "body" },
                { "id": "body", "component": "Column", "children": ["head", "summary", "stats", "charts", "bars", "progress", "checks", "actions"], "gap": 10 },
                { "id": "head", "component": "Row", "children": ["title", "status"], "align": "center" },
                { "id": "title", "component": "Text", "text": { "@path": "/title" }, "variant": "title" },
                { "id": "status", "component": "Badge", "text": { "@path": "/status" }, "tone": "success" },
                { "id": "summary", "component": "Text", "text": { "@path": "/summary" }, "variant": "muted" },
                { "id": "stats", "component": "Row", "children": ["stat_checks", "stat_warn", "stat_time"], "gap": 8 },
                { "id": "stat_checks", "component": "Stat", "label": "Checks", "value": { "@path": "/stats/checks" }, "delta": { "@path": "/stats/checks_delta" }, "tone": "success" },
                { "id": "stat_warn", "component": "Stat", "label": "Warnings", "value": { "@path": "/stats/warnings" }, "delta": { "@path": "/stats/warnings_delta" }, "tone": "warn" },
                { "id": "stat_time", "component": "Stat", "label": "Duration", "value": { "@path": "/stats/duration" }, "delta": { "@path": "/stats/duration_delta" }, "tone": "info" },
                { "id": "charts", "component": "Row", "children": ["range_tabs", "mix"], "gap": 12 },
                { "id": "range_tabs", "component": "Tabs", "title": "Range", "value": "7d", "items": [
                    { "label": "7d", "value": "7d", "child": "range_7d" },
                    { "label": "30d", "value": "30d", "child": "range_30d" },
                    { "label": "90d", "value": "90d", "child": "range_90d" }
                ] },
                { "id": "range_7d", "component": "Column", "children": ["range_7d_chart"] },
                { "id": "range_7d_chart", "component": "Chart", "chartType": "area", "title": "Test duration · 7 days", "labels": { "@path": "/ranges/7d/labels" }, "values": { "@path": "/ranges/7d/values" }, "height": 150, "tone": "info" },
                { "id": "range_30d", "component": "Column", "children": ["range_30d_chart"] },
                { "id": "range_30d_chart", "component": "Chart", "chartType": "area", "title": "Test duration · 30 days", "labels": { "@path": "/ranges/30d/labels" }, "values": { "@path": "/ranges/30d/values" }, "height": 150, "tone": "success" },
                { "id": "range_90d", "component": "Column", "children": ["range_90d_chart"] },
                { "id": "range_90d_chart", "component": "Chart", "chartType": "area", "title": "Test duration · 90 days", "labels": { "@path": "/ranges/90d/labels" }, "values": { "@path": "/ranges/90d/values" }, "height": 150, "tone": "warn" },
                { "id": "mix", "component": "Chart", "chartType": "donut", "title": "Check mix", "items": { "@path": "/mix" }, "centerLabel": "checks", "centerValue": "3" },
                { "id": "bars", "component": "Chart", "chartType": "bar", "title": "Duration by check", "items": { "@path": "/bars" } },
                { "id": "progress", "component": "Progress", "label": "Checks passed", "value": { "@path": "/progress" }, "showValue": true },
                { "id": "checks", "component": "Table", "title": "Checks", "columns": [
                    { "key": "name", "label": "Check" },
                    { "key": "result", "label": "Result" },
                    { "key": "time", "label": "Time" }
                ], "rows": { "@path": "/checks" }, "empty": "No checks have run yet." },
                { "id": "actions", "component": "Row", "children": ["rerun", "open"], "gap": 6 },
                { "id": "rerun", "component": "Button", "child": "rerun_label", "variant": "primary", "action": { "event": { "name": "run_checks", "context": { "scope": "all" }, "userMessage": "Run the project checks again" } } },
                { "id": "rerun_label", "component": "Text", "text": "Run again" },
                { "id": "open", "component": "Button", "child": "open_label", "variant": "ghost", "action": { "event": { "name": "open_logs", "context": { "scope": "last" }, "userMessage": "Open the last check log" } } },
                { "id": "open_label", "component": "Text", "text": "Open log" }
            ],
            "data": {
                "title": "Verification dashboard",
                "status": "PASS",
                "summary": "3 of 3 checks passed. One warning remains in the migration path.",
                "progress": 1.0,
                "stats": {
                    "checks": "3/3",
                    "checks_delta": "all passing",
                    "warnings": "1",
                    "warnings_delta": "migration path",
                    "duration": "61s",
                    "duration_delta": "-12% vs last run"
                },
                "ranges": {
                    "7d": {
                        "labels": ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
                        "values": [72, 64, 58, 61, 55, 49, 42]
                    },
                    "30d": {
                        "labels": ["W1", "W2", "W3", "W4"],
                        "values": [68, 61, 57, 49]
                    },
                    "90d": {
                        "labels": ["Apr", "May", "Jun", "Jul", "Aug", "Sep"],
                        "values": [84, 76, 71, 66, 58, 49]
                    }
                },
                "mix": [
                    { "label": "Passed", "value": 3, "tone": "success" },
                    { "label": "Warnings", "value": 1, "tone": "warn" }
                ],
                "bars": [
                    { "label": "cargo check", "value": 42, "tone": "info" },
                    { "label": "bun run selftest", "value": 18, "tone": "success" },
                    { "label": "git diff --check", "value": 1, "tone": "neutral" }
                ],
                "checks": [
                    { "name": "cargo check", "result": "passed", "time": "42s" },
                    { "name": "bun run selftest", "result": "passed", "time": "18s" },
                    { "name": "git diff --check", "result": "passed", "time": "1s" }
                ]
            },
            "createdAt": 0,
            "updatedAt": 0
        })),
        ..ChatMessage::new("ui-demo".into(), Role::Assistant)
    });
}

/// Snapshot scene for local keypads, displays and a slider.
pub fn seed_ui_calc(state: &mut State) {
    seed_chat(state);
    state.show_splash = false;
    state.show_project_picker = false;
    state.status = "Input lab · MaxxUI".into();
    state.messages.push(ChatMessage {
        id: "ui-calc".into(),
        role: Role::Assistant,
        text: "Local inputs stay in the surface; only an explicit submit reaches me.".into(),
        ui: Some(json!({
            "surfaceId": "ui-calc",
            "catalogId": "maxx://catalogs/maxxui/v1/catalog.json",
            "title": "Input lab",
            "revision": 1,
            "components": [
                { "id": "root", "component": "Card", "child": "body" },
                { "id": "body", "component": "Column", "children": ["tabs", "volume_display", "volume"], "gap": 10 },
                { "id": "tabs", "component": "Tabs", "title": "Input mode", "value": "calc", "items": [
                    { "label": "Calculator", "value": "calc", "child": "panel_calc" },
                    { "label": "Number", "value": "number", "child": "panel_number" },
                    { "label": "Letters", "value": "letters", "child": "panel_letters" },
                    { "label": "Direction", "value": "direction", "child": "panel_direction" }
                ] },
                { "id": "panel_calc", "component": "Column", "children": ["calc_display", "calc_pad"] },
                { "id": "calc_display", "component": "Display", "label": "Calculator", "value": { "@path": "/calc" }, "placeholder": "0" },
                { "id": "calc_pad", "component": "Keypad", "mode": "calculator", "value": { "@path": "/calc" }, "action": { "event": { "name": "submit_calc", "context": { "field": "calc" }, "userMessage": "Submit the calculator value" } } },
                { "id": "panel_number", "component": "Column", "children": ["number_display", "number_pad"] },
                { "id": "number_display", "component": "Display", "label": "Number pad", "value": { "@path": "/number" }, "placeholder": "0" },
                { "id": "number_pad", "component": "Keypad", "mode": "number", "value": { "@path": "/number" }, "action": { "event": { "name": "submit_number", "context": { "field": "number" }, "userMessage": "Submit the number" } } },
                { "id": "panel_letters", "component": "Column", "children": ["letters_display", "letters_pad"] },
                { "id": "letters_display", "component": "Display", "label": "Letter pad", "value": { "@path": "/letters" }, "placeholder": "Type here" },
                { "id": "letters_pad", "component": "Keypad", "mode": "letters", "value": { "@path": "/letters" }, "action": { "event": { "name": "submit_text", "context": { "field": "letters" }, "userMessage": "Submit the typed text" } } },
                { "id": "panel_direction", "component": "Column", "children": ["direction_display", "direction_pad"] },
                { "id": "direction_display", "component": "Display", "label": "Direction pad", "value": { "@path": "/direction" }, "placeholder": "Press a direction" },
                { "id": "direction_pad", "component": "Keypad", "mode": "direction", "value": { "@path": "/direction" } },
                { "id": "volume_display", "component": "Display", "label": "Volume", "value": { "@path": "/volume" }, "prefix": "" },
                { "id": "volume", "component": "Slider", "label": "Drag to set volume", "value": { "@path": "/volume" }, "min": 0, "max": 100, "step": 1 }
            ],
            "data": { "calc": "", "number": "", "letters": "", "direction": "", "volume": 40 },
            "createdAt": 0,
            "updatedAt": 0
        })),
        ..ChatMessage::new("ui-calc".into(), Role::Assistant)
    });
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
    state.timeouts.tools = json!({ "repo_shell": 300000 });
    state.timeout_overrides_edit = TextEdit::new("{\"repo_shell\":300000}");
    state.mcp_servers = vec![
        McpServerInfo {
            id: "odoo".into(),
            name: "Odoo".into(),
            description: "Demo MCP server".into(),
            command: "bun".into(),
            args: vec!["mcp/odoo.ts".into()],
            cwd: String::new(),
            permissions: vec!["repo:read".into(), "network".into()],
            env_ref_keys: vec!["ODOO_TOKEN".into()],
            enabled: true,
            builtin: false,
            status: "unknown".into(),
            tool_count: 0,
            error: String::new(),
            loading: false,
        },
    ];
    state.status = "Controls · model, key, folder, approval, timeouts, MCP".into();
}

/// Headless scene for the long-running process dock.
pub fn seed_processes(state: &mut State) {
    seed_chat(state);
    state.show_processes = true;
    state.processes = vec![
        ProcessInfo {
            id: "process-demo".into(),
            name: "dev server".into(),
            command: "bun run dev -- --port 5173".into(),
            cwd: "~/runemaxx/demo".into(),
            session_id: "demo-1".into(),
            pid: 4821,
            started_at: 0,
            elapsed_ms: 42_000,
            status: "running".into(),
            exit_code: None,
            url: "http://localhost:5173".into(),
            tail: "VITE v6.0.0 ready in 412 ms\n  ➜  Local: http://localhost:5173/\n".into(),
        },
        ProcessInfo {
            id: "process-done".into(),
            name: "watcher".into(),
            command: "bun run watch".into(),
            cwd: "~/runemaxx/demo".into(),
            session_id: "demo-1".into(),
            pid: 4810,
            started_at: 0,
            elapsed_ms: 180_000,
            status: "exited".into(),
            exit_code: Some(0),
            url: String::new(),
            tail: "[exit 0]\n".into(),
        },
    ];
    state.status = "Processes · 2 tracked · one URL detected".into();
}

pub fn seed_diff(state: &mut State) {
    seed_chat(state);
    state.diff = Some(AppDiff::new(&DiffPayload {
        path: "src/net/backoff.rs".into(),
        before: "fn backoff(attempt: u32) -> Duration {\n    Duration::from_millis(100 * 2u64.pow(attempt))\n}\n".into(),
        after: "fn backoff(attempt: u32) -> Duration {\n    let base = 100 * 2u64.pow(attempt);\n    let jitter = rand::thread_rng().gen_range(0..=base / 5);\n    Duration::from_millis(base + jitter)\n}\n".into(),
    }));
}
