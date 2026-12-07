use rune::{
    col, color::hex, el, icon, row, text, Color, Cx, El, Icon, ScrollSpec, SurfaceFit, TextEdit,
    TextStyle,
};
use rune_kit::diff::DiffView;
use rune_kit::markdown::{Markdown, MarkdownStyle};
use rune_kit::shell::{SidebarToggle, SplitView, Toolbar};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, PaletteSeed, TextArea, TextInput};
use serde_json::Value;

static UI_ICON: Icon = Icon {
    name: "maxxui-grid",
    view: 16.0,
    body: r#"<rect x="1.5" y="1.5" width="5.8" height="5.8" rx="1.5" fill="currentColor"/><rect x="8.7" y="1.5" width="5.8" height="5.8" rx="1.5" fill="currentColor" opacity="0.62"/><rect x="1.5" y="8.7" width="5.8" height="5.8" rx="1.5" fill="currentColor" opacity="0.62"/><rect x="8.7" y="8.7" width="5.8" height="5.8" rx="1.5" fill="currentColor" opacity="0.34"/>"#,
};

use crate::state::{
    answer_approval, cancel_delete_project, clear_diagnostics, close_diff, confirm_delete_project, toggle_diagnostics,
    copy_process_logs, create_project, delete_session, diagnostics_text,
    new_session, refresh_process_logs, refresh_processes, remove_mcp_server, remove_process, request_delete_project,
    toggle_process_expanded, toggle_tool_expanded,
    request_project_export, restart_process, retry_turn, save_api_key, save_maxx_home,
    save_mcp_server, save_timeouts, save_web_search, cycle_web_search_provider, select_project, select_session, send_prompt, set_approval_mode,
    set_model, set_provider, set_ui_scale, start_process, stop_process, toggle_auto_approve,
    apply_custom_model, refresh_models,
    toggle_mcp_server, toggle_prefer_mcp_tools, toggle_theme, toggle_ui_panel, tool_label, ApprovalMode, ChatMessage,
    ProcessInfo, Role, SessionMeta, SettingsTab, State, TurnPhase,
};

fn scale_text_style(s: TextStyle, scale: f32) -> TextStyle {
    TextStyle {
        size: (s.size * scale).round(),
        line_height: if s.line_height > 0.0 { (s.line_height * scale).round() } else { 0.0 },
        tracking: s.tracking * scale,
        ..s
    }
}

fn sc(v: f32, k: &Kit) -> f32 { (v * k.ty.ui.size / 13.0).round() }

fn label(k: &Kit) -> TextStyle {
    TextStyle::new((10.0 * (k.ty.ui.size / 13.0)).round().max(9.0), 700.0).tracking(1.2 * (k.ty.ui.size / 13.0))
}

fn title(k: &Kit) -> TextStyle {
    TextStyle::new((18.0 * (k.ty.ui.size / 13.0)).round().max(14.0), 650.0).tracking(-0.2 * (k.ty.ui.size / 13.0))
}

/// Two flat, opaque themes. The derived palette supplies surfaces and controls; the text
/// ramp is overridden so even small labels clear 4.5:1 against every surface we paint.
fn kit(dark: bool, scale: f32) -> Kit {
    let (bg, fg, accent, muted, faint) = if dark {
        (
            hex("#080A0E").expect("dark bg"),
            hex("#F5F7FA").expect("dark fg"),
            hex("#93CCFF").expect("dark accent"),
            hex("#C8CED8").expect("dark muted"),
            hex("#9AA3AF").expect("dark faint"),
        )
    } else {
        (
            hex("#FBFCFE").expect("light bg"),
            hex("#101317").expect("light fg"),
            hex("#0066D6").expect("light accent"),
            hex("#3C4148").expect("light muted"),
            hex("#59606A").expect("light faint"),
        )
    };
    let mut k = Kit::from_palette(PaletteSeed { bg, fg, accent });
    k.c.text_muted = muted;
    k.c.text_faint = faint;
    if (scale - 1.0).abs() > f32::EPSILON {
        k.ty.ui = scale_text_style(k.ty.ui, scale);
        k.ty.ui_medium = scale_text_style(k.ty.ui_medium, scale);
        k.ty.ui_compact = scale_text_style(k.ty.ui_compact, scale);
        k.ty.small = scale_text_style(k.ty.small, scale);
        k.ty.small_medium = scale_text_style(k.ty.small_medium, scale);
        k.ty.body = scale_text_style(k.ty.body, scale);
        k.ty.body_medium = scale_text_style(k.ty.body_medium, scale);
        k.ty.text_small = scale_text_style(k.ty.text_small, scale);
        k.ty.text_small_medium = scale_text_style(k.ty.text_small_medium, scale);
        k.ty.text_xsmall = scale_text_style(k.ty.text_xsmall, scale);
        k.ty.text_xsmall_medium = scale_text_style(k.ty.text_xsmall_medium, scale);
        k.ty.mono = scale_text_style(k.ty.mono, scale);
        k.radius.xs = (k.radius.xs * scale).round();
        k.radius.sm = ((k.radius.sm * scale).round() + 1.0).clamp(4.0, 14.0);
        k.radius.md = ((k.radius.md * scale).round() + 1.0).clamp(6.0, 24.0);
        k.radius.lg = ((k.radius.lg * scale).round() + 2.0).clamp(10.0, 34.0);
        k.metrics.disclosure_header_height = Some((k.metrics.disclosure_header_height.unwrap_or(32.0) * scale).round());
        k.metrics.text_area_min_height = Some((k.metrics.text_area_min_height.unwrap_or(80.0) * scale).round());
        k.metrics.divider_thickness = Some((k.metrics.divider_thickness.unwrap_or(1.0) * scale).max(1.0));
    } else {
        k.radius.sm = (k.radius.sm + 1.0).clamp(4.0, 14.0);
        k.radius.md = (k.radius.md + 1.0).clamp(6.0, 24.0);
        k.radius.lg = (k.radius.lg + 2.0).clamp(10.0, 34.0);
    }
    k
}

fn ink(k: &Kit) -> Color { k.c.text_base }
fn soft(k: &Kit) -> Color { k.c.text_muted }
fn dim(k: &Kit) -> Color { k.c.text_faint }
fn accent(k: &Kit) -> Color { k.c.text_accent }
fn danger(k: &Kit) -> Color { k.c.danger.fg }
fn success(k: &Kit) -> Color { k.c.success.fg }

fn markdown_style(k: &Kit) -> MarkdownStyle {
    let s = k.ty.ui.size / 13.0;
    MarkdownStyle::from_kit(k)
        .inline_code_text(accent(k))
        .body_font(TextStyle { size: (15.0 * s).round(), line_height: (24.0 * s).round(), ..k.ty.body })
        .code_block_font(TextStyle { size: (13.0 * s).round(), line_height: (21.0 * s).round(), ..k.ty.mono })
}

fn el_none() -> El { col().h(0.0) }

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = kit(s.dark, s.ui_scale);

    let main = col()
        .key("main")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(
            el().key("background")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .fill(k.c.page),
        )
        .child(header(s, &k))
        .child(if s.show_settings { settings(s, &k) } else { el_none() })
        .child(transcript(s, &k).grow(1.0))
        .child(approvals(s, &k))
        .child(diagnostics(s, &k))
        .child(turn_banner(s, &k))
        .child(composer(s, &k))
        .child(project_picker(s, &k))
        .child(splash(s, &k));

    let running = s.processes.iter().filter(|p| p.status == "running").count();
    let failed = s.processes.iter().filter(|p| p.status != "running" && p.exit_code.unwrap_or(0) != 0).count();
    let ui_count = s.messages.iter().filter(|message| message.ui.is_some()).count();
    let ui_control = if ui_count > 0 {
        Button::new(format!("UI {ui_count}"))
            .icon(&UI_ICON)
            .control_size(ControlSize::Small)
            .variant(if s.show_ui_panel { ButtonVariant::Contrast } else { ButtonVariant::Outline })
            .help("Open the newest MaxxUI surface")
            .on_press(toggle_ui_panel)
            .build(&k)
            .key("ui-panel-toggle")
            .w(76.0)
    } else {
        el_none()
    };
    let process_label = if running > 0 { format!("Processes {running}") } else { "Processes".into() };
    let processes_btn = Button::new(process_label)
        .control_size(ControlSize::Small)
        .variant(if s.show_processes { ButtonVariant::Contrast } else { ButtonVariant::Outline })
        .on_press(|s: &mut State| {
            s.show_processes = !s.show_processes;
            if s.show_processes {
                s.show_ui_panel = false;
                refresh_processes(s);
            }
        })
        .build(&k)
        .key("processes-toggle")
        .w(if running > 0 { 104.0 } else { 86.0 });
    let processes_control = {
        let mut wrap = row().key("processes-wrap").gap(4.0).items_center().child(processes_btn);
        if running > 0 || failed > 0 {
            let (badge_bg, badge_fg, badge_text) = if running > 0 {
                (k.c.success.bg, success(&k), running.to_string())
            } else {
                (k.c.danger.bg, danger(&k), "!".into())
            };
            wrap = wrap.child(
                row().key("processes-badge")
                    .h(18.0).min_w(18.0).px(5.0).radius(9.0)
                    .items_center().justify_center()
                    .fill(badge_bg)
                    .border(1.0, badge_fg)
                    .child(text(badge_text).font(k.ty.text_xsmall_medium).color(badge_fg)),
            );
        }
        wrap
    };

    let diff_control = if s.diff.is_some() {
        Button::new("Diff")
            .control_size(ControlSize::Small)
            .variant(ButtonVariant::Contrast)
            .on_press(crate::state::close_diff)
            .build(&k)
            .key("diff-toggle")
            .w(52.0)
    } else {
        el_none()
    };

    let toolbar = Toolbar::new()
        .trailing(
            row().gap(6.0).items_center()
                .child(ui_control)
                .child(diff_control)
                .child(
                    Button::new(if s.dark { "Dark" } else { "Light" })
                        .control_size(ControlSize::Small)
                        .variant(ButtonVariant::Outline)
                        .on_press(toggle_theme)
                        .build(&k)
                        .key("theme-toggle")
                        .w(64.0),
                )
                .child(processes_control)
                .child({
                    let has = !s.diagnostics.is_empty();
                    Button::new("⚠")
                        .control_size(ControlSize::Small)
                        .variant(if s.show_diagnostics { ButtonVariant::Contrast } else if has { ButtonVariant::Outline } else { ButtonVariant::Ghost })
                        .on_press(toggle_diagnostics)
                        .build(&k)
                        .key("diagnostics-toggle")
                        .w(32.0)
                })
                .child(
                    Button::new("Controls")
                        .control_size(ControlSize::Small)
                        .variant(if s.show_settings { ButtonVariant::Contrast } else { ButtonVariant::Outline })
                        .on_press(|s: &mut State| s.show_settings = !s.show_settings)
                        .build(&k)
                        .key("controls-toggle")
                        .w(78.0),
                ),
        );

    let mut split = SplitView::new(main)
        .sidebar(&s.sidebar, |s: &mut State| &mut s.sidebar, sidebar(s, &k))
        .toolbar(toolbar)
        .sidebar_toggle(SidebarToggle::new().size(ControlSize::Small).in_header())
        .titlebar_inset(cx.titlebar_inset())
        .frame_inset(8.0)
        .toolbar_in_panel();

    if s.show_ui_panel {
        split = split.inspector(&s.inspector, |s: &mut State| &mut s.inspector, ui_panel(s, &k));
    } else if s.diff.is_some() && s.show_processes {
        split = split.inspector(
            &s.inspector,
            |s: &mut State| &mut s.inspector,
            row()
                .key("right-inspector")
                .w_full()
                .h_full()
                .min_w(0.0)
                .min_h(0.0)
                .child(col().grow(1.0).min_w(0.0).h_full().min_h(0.0).child(diff_pane(s, &k)))
                .child(col().w(380.0).min_w(320.0).h_full().min_h(0.0).border(1.0, k.c.border_base).child(processes_panel(s, &k))),
        );
    } else if s.diff.is_some() {
        split = split.inspector(&s.inspector, |s: &mut State| &mut s.inspector, diff_pane(s, &k));
    } else if s.show_processes {
        split = split.inspector(&s.inspector, |s: &mut State| &mut s.inspector, processes_panel(s, &k));
    }

    // One brand only, in the title bar beside the sidebar toggle — never a second copy in the
    // toolbar. Closed sidebars keep a compact mark next to the reopen button.
    col()
        .key("app-shell")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(split.build(&k))
        .child(titlebar_brand(s, &k, cx.titlebar_inset()))
}

fn brand_mark(s: &State, k: &Kit, size: f32) -> El {
    if let Some(logo) = &s.logo {
        el().key("brand-mark").size(size, size).radius(size * 0.24)
            .pixels_fit(logo.pixels(), SurfaceFit::Fit)
    } else {
        el().key("brand-mark-fallback").size(size, size).radius(size * 0.24)
            .fill(k.c.bg_contrast).center()
            .child(text("M").font(k.ty.ui_medium).color(k.c.text_contrast))
    }
}

fn brand(s: &State, k: &Kit) -> El {
    row()
        .key("brand")
        .gap(10.0)
        .items_center()
        .child(brand_mark(s, k, 34.0))
        .child(
            col().gap(1.0)
                .child(text("Maxx").font(TextStyle::new(17.0, 750.0).tracking(-0.4)).color(ink(k)))
                .child(
                    row().gap(5.0).items_center()
                        .child(el().w(14.0).h(2.0).radius(1.0).fill(accent(k)))
                        .child(text("AGENTIC STUDIO").font(TextStyle::new(9.0, 700.0).tracking(1.4)).color(dim(k))),
                ),
        )
}

/// The title bar's leading brand. It follows the sidebar toggle instead of duplicating the logo
/// in the toolbar: full wordmark while the sidebar is open, icon-only when it is hidden.
fn titlebar_brand(s: &State, k: &Kit, inset: f32) -> El {
    let brand_el = if s.sidebar.is_open() {
        brand(s, k).key("titlebar-brand").absolute(10.0, 6.0)
    } else {
        let toggle_left = if inset > 0.0 { inset + 8.0 } else { 12.0 };
        brand_mark(s, k, 30.0)
            .key("titlebar-mark")
            .absolute(toggle_left + 28.0, 13.0)
    };
    brand_el.window_drag().raise()
}
/// Combined project header and permission controls to save vertical room.
fn header(s: &State, k: &Kit) -> El {
    let mode = s.selected_mode();
    let waiting = s.approvals.len();
    let modes = row().key("approval-modes").gap(4.0).items_center().children([
        ApprovalMode::Ask,
        ApprovalMode::Auto,
        ApprovalMode::Locked,
    ].into_iter().map(|m| {
        Button::new(m.label())
            .control_size(ControlSize::Small)
            .variant(if mode == m { ButtonVariant::Contrast } else { ButtonVariant::Outline })
            .on_press(move |s: &mut State| set_approval_mode(s, m))
            .build(k)
            .key(format!("approval-mode-{}", m.wire()))
            .w(78.0)
    }));
    let nexus_active = s.prefer_mcp_tools;
    let nexus = row()
        .key("nexus-mode")
        .h(sc(28.0, k))
        .px(sc(10.0, k))
        .gap(6.0)
        .items_center()
        .radius(sc(14.0, k))
        .fill(if nexus_active { k.c.info.bg } else { k.c.layer_02 })
        .border(1.0, if nexus_active { accent(k) } else { k.c.border_base })
        .on_press(toggle_prefer_mcp_tools)
        .child(el().size(6.0, 6.0).radius(3.0).fill(if nexus_active { accent(k) } else { dim(k) }))
        .child(text(if nexus_active { "NEXUS ON" } else { "NEXUS" }).font(k.ty.small_medium).color(if nexus_active { accent(k) } else { soft(k) }));

    row()
        .key("header")
        .w_full()
        .h(sc(38.0, k))
        .px(12.0)
        .gap(8.0)
        .items_center()
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
        .child(text("PROJECT").font(label(k)).color(dim(k)))
        .child(text(s.cwd.clone()).font(k.ty.text_xsmall).color(soft(k)).max_w(300.0).truncate_middle().shrink())
        .child(row().grow(1.0))
        .child(text("PERMISSIONS").font(label(k)).color(dim(k)))
        .child(modes)
        .child(el().w(1.0).h(16.0).fill(k.c.border_base))
        .child(nexus)
        .child(if waiting > 0 {
            row().px(8.0).py(2.0).radius(6.0).fill(k.c.danger.bg).border(1.0, danger(k))
                .child(text(format!("{waiting} waiting")).font(k.ty.text_xsmall_medium).color(danger(k)))
        } else { el_none() })}

fn sidebar(s: &State, k: &Kit) -> El {
    let mut sessions = col()
        .key("session-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(3.0)
        .scroll(ScrollSpec::stick_bottom());

    for session in &s.sessions {
        sessions = sessions.child(session_row(session, s.selected == session.id, k));
    }

    col()
        .key("sidebar")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(14.0)
        .gap(12.0)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
        .child(el().key("sidebar-title-gap").h(6.0))
        .child(
            row().key("sessions-caption").w_full().items_center()
                .child(text("SESSIONS").font(label(k)).color(dim(k)))
                .child(row().grow(1.0))
                .child(text(format!("{:02}", s.sessions.len())).font(k.ty.small).color(soft(k))),
        )
        .child(sessions)
        .child(
            Button::new("+  New session")
                .variant(ButtonVariant::Outline)
                .control_size(ControlSize::Small)
                .on_press(new_session)
                .build(k)
                .key("new-session")
                .w_full(),
        )
        .child(project_panel(s, k))
}

fn session_row(session: &SessionMeta, selected: bool, k: &Kit) -> El {
    let id = session.id.clone();
    let close_id = session.id.clone();
    let dot = if session.running {
        accent(k)
    } else if selected {
        k.c.border_strong
    } else {
        k.c.border_base
    };
    row()
        .key(format!("session-{}", session.id))
        .w_full()
        .min_h(22.0)
        .min_w(0.0)
        .px(6.0)
        .py(1.0)
        .gap(6.0)
        .items_center()
        .fill(if selected { k.c.layer_03 } else { k.alpha(k.c.page, 0.0) })
        .border(1.0, if selected { k.alpha(accent(k), 0.45) } else { k.alpha(k.c.page, 0.0) })
        .radius(6.0)
        .on_press(move |s: &mut State| select_session(s, id.clone()))
        .child(el().size(6.0, 6.0).radius(3.0).fill(dot))
        .child(
            text(session.title.clone())
                .font(k.ty.small)
                .color(if selected { ink(k) } else { soft(k) })
                .truncate_middle()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            Button::new("\u{00D7}")
                .control_size(ControlSize::Mini)
                .variant(ButtonVariant::Ghost)
                .on_press(move |s: &mut State| delete_session(s, close_id.clone()))
                .build(k)
                .key(format!("session-close-{}", session.id))
                .w(18.0),
        )
}
fn project_panel(s: &State, k: &Kit) -> El {
    let body = if let Some(pending) = s.pending_delete.as_ref() {
        let matches = s.delete_confirm_edit.text.trim() == pending.name;
        col()
            .key("delete-confirm")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(7.0)
            .child(
                text(format!("Delete \"{}\" permanently?", pending.name))
                    .font(k.ty.small_medium).color(danger(k)).w_full().wrap().max_lines(2),
            )
            .child(
                text(format!("Type {} to confirm — this cannot be undone.", pending.name))
                    .font(k.ty.small).color(soft(k)).w_full().min_w(0.0).wrap().max_lines(2),
            )
            .child(
                row().key("delete-confirm-row").w_full().gap(6.0).items_center()
                    .child(
                        TextInput::new(&s.delete_confirm_edit)
                            .label("Confirm project name")
                            .placeholder(pending.name.clone())
                            .invalid(!matches && !s.delete_confirm_edit.text.is_empty())
                            .on_edit(|s: &mut State| &mut s.delete_confirm_edit)
                            .on_submit(|s, _tx| confirm_delete_project(s))
                            .build(k)
                            .key("delete-confirm-input")
                            .grow(1.0)
                            .min_w(0.0)
                            .shrink(),
                    )
                    .child(
                        Button::new("Cancel")
                            .control_size(ControlSize::Small)
                            .variant(ButtonVariant::Outline)
                            .on_press(cancel_delete_project)
                            .build(k)
                            .key("cancel-delete")
                            .w(52.0),
                    )
                    .child(
                        Button::new("Delete")
                            .control_size(ControlSize::Small)
                            .variant(ButtonVariant::Danger)
                            .disabled(!matches)
                            .on_press(confirm_delete_project)
                            .build(k)
                            .key("confirm-delete")
                            .w(54.0),
                    ),
            )
            .child(
                text("Only folders directly in MAXX home can be deleted.")
                    .font(k.ty.small).color(dim(k)).w_full().wrap().max_lines(2),
            )
    } else {
        let mut list = col()
            .key("project-list")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(4.0)
            .scroll(ScrollSpec::stick_bottom());
        for project in &s.projects {
            let select_path = project.path.clone();
            let export_path = project.path.clone();
            let export_name = project.name.clone();
            let delete_path = project.path.clone();
            let active = project.path == s.cwd;
            list = list.child(
                row().key(format!("project-row-{}", project.name)).w_full().min_w(0.0).gap(4.0).items_center()
                    .child(
                        Button::new(if active { format!("•  {}", project.name) } else { project.name.clone() })
                            .control_size(ControlSize::Small)
                            .variant(if active { ButtonVariant::Contrast } else { ButtonVariant::Ghost })
                            .on_press(move |s: &mut State| select_project(s, select_path.clone()))
                            .build(k)
                            .key(format!("project-{}", project.name))
                            .grow(1.0)
                            .min_w(0.0)
                            .shrink(),
                    )
                    .child(
                        Button::new("ZIP")
                            .control_size(ControlSize::Mini)
                            .variant(ButtonVariant::Outline)
                            .help(format!("Export {} as a ZIP", project.name))
                            .on_press_tx(move |s: &mut State, tx| {
                                request_project_export(s, tx, export_path.clone(), export_name.clone())
                            })
                            .build(k)
                            .key(format!("export-project-{}", project.name))
                            .w(34.0),
                    )
                    .child(
                        Button::new("×")
                            .control_size(ControlSize::Mini)
                            .variant(ButtonVariant::Ghost)
                            .help(format!("Delete {}", project.name))
                            .on_press(move |s: &mut State| request_delete_project(s, delete_path.clone()))
                            .build(k)
                            .key(format!("delete-project-{}", project.name))
                            .w(22.0),
                    ),
            );
        }
        if s.projects.is_empty() {
            list = list.child(
                col().w_full().gap(4.0)
                    .child(text("No projects yet").font(k.ty.small_medium).color(ink(k)))
                    .child(text("Create your first project below, or open an existing folder in your MAXX home.").font(k.ty.small).color(soft(k)).w_full().wrap()),
            );
        }
        col()
            .key("project-body")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(7.0)
            .child(
                text(if s.projects.is_empty() {
                    "Create a project folder to get started, or add one in your MAXX home."
                } else {
                    "Select a project to work in · ZIP to export · × to delete."
                })
                    .font(k.ty.small).color(if s.projects.is_empty() { soft(k) } else { dim(k) }).w_full().min_w(0.0).wrap().max_lines(2),
            )
            .child(list)
            .child(
                row().key("project-create").w_full().gap(6.0)
                    .child(
                        TextInput::new(&s.new_project_edit)
                            .label("New folder")
                            .placeholder("e.g. web-app")
                            .on_edit(|s: &mut State| &mut s.new_project_edit)
                            .on_submit(|s, _tx| create_project(s))
                            .build(k)
                            .key("new-project")
                            .grow(1.0)
                            .min_w(0.0)
                            .shrink(),
                    )
                    .child(
                        Button::new("Create")
                            .control_size(ControlSize::Small)
                            .variant(ButtonVariant::Contrast)
                            .on_press(create_project)
                            .build(k)
                            .key("create-project")
                            .w(58.0),
                    ),
            )
    };

    col()
        .key("project-panel")
        .w_full()
        .h(236.0)
        .gap(7.0)
        .padding(10.0)
        .radius(8.0)
        .fill(k.c.layer_02)
        .border(1.0, if s.projects.is_empty() { accent(k) } else { k.c.border_base })
        .child(
            row().key("project-caption").w_full().items_center()
                .child(text("PROJECTS").font(label(k)).color(dim(k)))
                .child(row().grow(1.0))
                .child(text(format!("{:02}", s.projects.len())).font(k.ty.small).color(soft(k))),
        )
        .child(body)
}

fn splash(s: &State, k: &Kit) -> El {
    if !s.show_splash {
        return el_none();
    }
    let mark = if let Some(logo) = &s.logo {
        el().size(88.0, 88.0).radius(18.0).pixels_fit(logo.pixels(), SurfaceFit::Fit)
    } else {
        el().size(88.0, 88.0).radius(18.0).fill(k.c.bg_contrast).center()
            .child(text("M").font(title(k)).color(k.c.text_contrast))
    };
    col()
        .key("splash-overlay")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(k.c.page)
        .center()
        .raise()
        .child(
            col()
                .key("splash-card")
                .gap(14.0)
                .items_center()
                .child(mark)
                .child(text("Maxx").font(title(k)).color(ink(k)))
                .child(text("Starting agent…").font(k.ty.body).color(soft(k)))
                .child(text(&s.status).font(k.ty.small).color(dim(k)).max_w(420.0).wrap()),
        )
}

fn project_picker(s: &State, k: &Kit) -> El {
    if !s.show_project_picker {
        return el_none();
    }
    let mut project_list = col().key("picker-projects").w_full().min_w(0.0).gap(6.0).max_h(sc(260.0, k)).scroll(ScrollSpec::default());
    if s.projects.is_empty() {
        project_list = project_list.child(
            text("No projects found in your MAXX home yet. Create one below to get started.")
                .font(k.ty.small).color(soft(k)).w_full().wrap(),
        );
    } else {
        for project in s.projects.iter().take(30) {
            let select_path = project.path.clone();
            let active = project.path == s.cwd;
            project_list = project_list.child(
                Button::new(if active { format!("•  {}  (current)", project.name) } else { project.name.clone() })
                    .control_size(ControlSize::Small)
                    .variant(if active { ButtonVariant::Contrast } else { ButtonVariant::Outline })
                    .on_press(move |s: &mut State| select_project(s, select_path.clone()))
                    .build(k)
                    .key(format!("picker-project-{}", project.name))
                    .w_full(),
            );
        }
    }

    col()
        .key("project-picker-overlay")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(k.c.page)
        .center()
        .raise()
        .child(
            col()
                .key("project-picker-card")
                .w(560.0)
                .max_w(560.0)
                .min_w(0.0)
                .padding(24.0)
                .gap(14.0)
                .radius(12.0)
                .fill(k.c.layer_02)
                .border(1.0, k.c.border_base)
                .child(text("Welcome to Maxx").font(title(k)).color(ink(k)))
                .child(text("Choose a project to work in, or create a new one. Projects keep your sessions, files, and agent work organized.").font(k.ty.body).color(soft(k)).w_full().wrap())
                .child(
                    col().w_full().gap(6.0)
                        .child(text("EXISTING PROJECTS").font(label(k)).color(dim(k)))
                        .child(project_list),
                )
                .child(
                    col().w_full().gap(6.0)
                        .child(text("CREATE NEW PROJECT").font(label(k)).color(dim(k)))
                        .child(
                            row().w_full().gap(8.0).items_center()
                                .child(
                                    TextInput::new(&s.new_project_edit)
                                        .label("New project")
                                        .placeholder("e.g. my-app")
                                        .on_edit(|s: &mut State| &mut s.new_project_edit)
                                        .on_submit(|s, _tx| create_project(s))
                                        .build(k)
                                        .key("picker-new-project")
                                        .grow(1.0)
                                        .min_w(0.0)
                                        .shrink(),
                                )
                                .child(
                                    Button::new("Create")
                                        .control_size(ControlSize::Small)
                                        .variant(ButtonVariant::Contrast)
                                        .on_press(create_project)
                                        .build(k)
                                        .key("picker-create-project")
                                        .w(72.0),
                                ),
                        ),
                )
                .child(
                    row().w_full().gap(8.0).items_center().justify_end()
                        .child(
                            Button::new("Continue in current folder")
                                .control_size(ControlSize::Small)
                                .variant(ButtonVariant::Ghost)
                                .on_press(|s: &mut State| s.show_project_picker = false)
                                .build(k)
                                .key("picker-dismiss")
                                .w(180.0),
                        ),
                ),
        )
}

fn ui_scale_settings(s: &State, k: &Kit) -> El {
    let current = (s.ui_scale * 100.0).round() as i32;
    let presets: [(i32, f32); 5] = [(85, 0.85), (95, 0.95), (100, 1.0), (115, 1.15), (130, 1.30)];
    let mut scale_row = row().key("ui-scale-presets").gap(6.0).items_center().flex_wrap();
    for (pct, value) in presets {
        let selected = (current - pct).abs() <= 2;
        scale_row = scale_row.child(
            Button::new(format!("{pct}%"))
                .control_size(ControlSize::Small)
                .variant(if selected { ButtonVariant::Contrast } else { ButtonVariant::Outline })
                .on_press(move |s: &mut State| set_ui_scale(s, value))
                .build(k)
                .key(format!("ui-scale-{pct}"))
                .w(52.0),
        );
    }
    row().key("ui-scale-row").w_full().min_w(0.0).gap(8.0).items_center()
        .child(text("DISPLAY").font(label(k)).color(dim(k)))
        .child(text(format!("UI scale {current}%")).font(k.ty.small).color(soft(k)))
        .child(scale_row)
        .child(row().grow(1.0))
        .child(text("Font size / zoom").font(k.ty.small).color(dim(k)).truncate_middle())
}

fn settings(s: &State, k: &Kit) -> El {
    let provider_buttons = row().key("providers").gap(5.0).items_center().flex_wrap()
        .children(s.providers.iter().map(|p| {
            let provider = p.id.clone();
            let selected = s.provider == p.id;
            let has_key = s.provider_has_key.get(&p.id).copied().unwrap_or(!p.needs_key || (s.provider == p.id && s.has_key));
            let label = if has_key { format!("{} \u{2713}", p.label) } else { p.label.clone() };
            Button::new(label)
                .control_size(ControlSize::Small)
                .variant(if selected { ButtonVariant::Contrast } else { ButtonVariant::Outline })
                .on_press(move |s: &mut State| set_provider(s, provider.clone()))
                .build(k)
                .key(format!("provider-{}-panel", p.id))
        }));

    let model_buttons = if let Some(current) = s.providers.iter().find(|p| p.id == s.provider) {
        let mut models: Vec<String> = if s.available_models.is_empty() {
            current.models.clone()
        } else {
            s.available_models.clone()
        };
        if !s.model.is_empty() && !models.iter().any(|m| m == &s.model) {
            models.insert(0, s.model.clone());
        }
        let mut row_el = row().key("models").gap(5.0).items_center().flex_wrap();
        for m in &models {
            let model = m.clone();
            let selected = s.model == *m;
            row_el = row_el.child(
                Button::new(m.clone())
                    .control_size(ControlSize::Small)
                    .variant(if selected { ButtonVariant::Contrast } else { ButtonVariant::Outline })
                    .on_press(move |s: &mut State| set_model(s, model.clone()))
                    .build(k)
                    .key(format!("model-{}", m.replace(['.', ':', '/'], "-"))),
            );
        }
        if models.is_empty() {
            row_el = row_el.child(text("No models configured").font(k.ty.small).color(dim(k)));
        }
        row_el
    } else {
        row().key("models").child(text("Select a provider").font(k.ty.small).color(dim(k)))
    };

    let key_ready = s.has_key || s.providers.iter()
        .find(|p| p.id == s.provider)
        .map_or(false, |p| !p.needs_key);
    let current_provider = s.providers.iter().find(|p| p.id == s.provider);
    let needs_key = current_provider.map_or(true, |p| p.needs_key);

    let tabs = row().key("settings-tabs").w_full().min_w(0.0).gap(4.0).items_center().flex_wrap()
        .children(SettingsTab::ALL.into_iter().map(|tab| {
            let selected = s.settings_tab == tab;
            Button::new(tab.label())
                .control_size(ControlSize::Small)
                .variant(if selected { ButtonVariant::Contrast } else { ButtonVariant::Outline })
                .on_press(move |s: &mut State| s.settings_tab = tab)
                .build(k)
                .key(format!("settings-tab-{:?}", tab))
        }))
        .child(row().grow(1.0))
        .child(Button::new("Close").control_size(ControlSize::Small).variant(ButtonVariant::Ghost)
            .on_press(|s: &mut State| s.show_settings = false).build(k).key("settings-close").w(52.0));

    let content = match s.settings_tab {
        SettingsTab::Model => col().w_full().min_w(0.0).gap(8.0)
            .child(
                col().w_full().min_w(0.0).gap(6.0)
                    .child(
                        row().w_full().min_w(0.0).gap(8.0).items_center()
                            .child(text("MODEL SETTINGS").font(label(k)).color(dim(k)))
                            .child(row().grow(1.0))
                            .child(text("\u{2713} = key stored").font(k.ty.small).color(dim(k)))
                            .child(
                                row().padding(3.0).px(7.0).radius(6.0)
                                    .fill(if key_ready { k.c.success.bg } else { k.c.danger.bg })
                                    .border(1.0, if key_ready { success(k) } else { danger(k) })
                                    .child(text(if key_ready { "KEY READY" } else { "KEY NEEDED" }).font(label(k)).color(if key_ready { success(k) } else { danger(k) })),
                            ),
                    )
                    .child(
                        row().w_full().min_w(0.0).gap(8.0).items_start()
                            .child(text("Provider").font(k.ty.small_medium).color(soft(k)).w(64.0))
                            .child(provider_buttons.grow(1.0).min_w(0.0).shrink()),
                    )
                    .child(
                        col().w_full().min_w(0.0).gap(5.0)
                            .child(
                                row().w_full().min_w(0.0).gap(8.0).items_start()
                                    .child(text("Model").font(k.ty.small_medium).color(soft(k)).w(64.0))
                                    .child(model_buttons.grow(1.0).min_w(0.0).shrink())
                                    .child(
                                        Button::new(if s.models_loading { "Loading..." } else { "Refresh list" })
                                            .control_size(ControlSize::Small)
                                            .variant(ButtonVariant::Ghost)
                                            .on_press(refresh_models)
                                            .build(k)
                                            .key("refresh-models")
                                            .w(88.0),
                                    ),
                            )
                            .child(
                                row().w_full().min_w(0.0).gap(6.0).items_center()
                                    .child(text("Custom").font(k.ty.small_medium).color(soft(k)).w(64.0))
                                    .child(
                                        TextInput::new(&s.custom_model_edit)
                                            .label("Custom model ID")
                                            .placeholder("Any model ID your provider supports")
                                            .on_edit(|s: &mut State| &mut s.custom_model_edit)
                                            .on_submit(|s, _tx| apply_custom_model(s))
                                            .build(k)
                                            .key("custom-model")
                                            .grow(1.0)
                                            .min_w(0.0),
                                    )
                                    .child(
                                        Button::new("Use model")
                                            .control_size(ControlSize::Small)
                                            .variant(ButtonVariant::Outline)
                                            .on_press(apply_custom_model)
                                            .build(k)
                                            .key("apply-custom-model")
                                            .w(84.0),
                                    ),
                            )
                            .child(
                                text(if !s.models_error.is_empty() {
                                    s.models_error.clone()
                                } else {
                                    "Presets are shortcuts. Use Custom for newly released models, or Refresh list to load the provider catalog.".into()
                                })
                                .font(k.ty.text_xsmall)
                                .color(if !s.models_error.is_empty() { danger(k) } else { soft(k) })
                                .w_full().min_w(0.0).wrap(),
                            ),
                    )
                    .child({
                        let provider_label = current_provider.map(|p| p.label.as_str()).unwrap_or(&s.provider);
                        let key_status = if !needs_key {
                            format!("{provider_label} does not require an API key")
                        } else if s.key_saving {
                            format!("Saving key for {provider_label}...")
                        } else if s.has_key {
                            format!("Key stored for {provider_label} - paste a new key to replace")
                        } else {
                            format!("No key stored for {provider_label}")
                        };
                        let key_color = if !needs_key || s.has_key { success(k) } else { danger(k) };
                        let save_label = if s.key_saving { "Saving..." } else { "Save key" };
                        col().w_full().min_w(0.0).gap(4.0)
                            .child(
                                row().w_full().min_w(0.0).gap(6.0).items_center()
                                    .child(
                                        TextArea::new(&s.api_key_edit)
                                            .label("API key")
                                            .placeholder(if !needs_key { "No API key required for this provider" } else if s.has_key { "Stored - paste to replace" } else { "Paste API key" })
                                            .secure().plain().width(None).rows(1)
                                            .on_edit(|s: &mut State| &mut s.api_key_edit)
                                            .build(k)
                                            .key("api-key")
                                            .grow(1.0).min_w(0.0).shrink(),
                                    )
                                    .child(Button::new(save_label).control_size(ControlSize::Small).on_press(save_api_key).build(k).key("save-key").w(72.0)),
                            )
                            .child(text(key_status).font(k.ty.small).color(if s.key_saving { soft(k) } else { key_color }).w_full().wrap())
                    }),
            )
            .child(
                row().w_full().min_w(0.0).gap(6.0).items_center()
                    .child(text("MAXX HOME").font(label(k)).color(dim(k)))
                    .child(
                        TextArea::new(&s.maxx_home_edit)
                            .label("Projects folder")
                            .placeholder(&s.maxx_home)
                            .plain().width(None).rows(1)
                            .on_edit(|s: &mut State| &mut s.maxx_home_edit)
                            .build(k)
                            .key("maxx-home")
                            .grow(1.0).min_w(0.0).shrink(),
                    )
                    .child(Button::new("Set folder").control_size(ControlSize::Small).on_press(save_maxx_home).build(k).key("set-home").w(78.0)),
            )
            .child(ui_scale_settings(s, k)),
        SettingsTab::Behavior => col().w_full().min_w(0.0).gap(10.0)
            .child(
                col().w_full().min_w(0.0).gap(6.0)
                    .child(
                        row().w_full().min_w(0.0).gap(8.0).items_center().flex_wrap()
                            .child(text("SESSION MODE").font(label(k)).color(dim(k)))
                            .children([ApprovalMode::Ask, ApprovalMode::Auto, ApprovalMode::Locked, ApprovalMode::Full].into_iter().map(|m| {
                                let selected = s.selected_mode() == m;
                                let is_full = m == ApprovalMode::Full;
                                Button::new(m.label())
                                    .control_size(ControlSize::Small)
                                    .variant(if selected { if is_full { ButtonVariant::Danger } else { ButtonVariant::Contrast } } else { ButtonVariant::Outline })
                                    .on_press(move |s: &mut State| set_approval_mode(s, m))
                                    .build(k)
                                    .key(format!("behavior-mode-{}", m.wire()))
                                    .w(if is_full { 76.0 } else { 78.0 })
                            }))
                            .child(text(s.selected_mode().detail()).font(k.ty.small).color(soft(k)).w_full().min_w(0.0).wrap()),
                    )
                    .child(if s.confirm_full_mode {
                        row().w_full().min_w(0.0).gap(8.0).items_center().padding(8.0).radius(8.0)
                            .fill(k.c.danger.bg).border(1.0, danger(k))
                            .child(text("Unsafe: Allow all runs every action, including destructive shell/file commands and public binds, with no approval prompts. Click Allow all again to confirm.").font(k.ty.small).color(danger(k)).grow(1.0).min_w(0.0).wrap())
                    } else if s.selected_mode() == ApprovalMode::Full {
                        row().w_full().min_w(0.0).gap(8.0).items_center().padding(8.0).radius(8.0)
                            .fill(k.c.danger.bg).border(1.0, danger(k))
                            .child(text("Allow all is active. No approval prompts will be shown.").font(k.ty.small).color(danger(k)).grow(1.0).min_w(0.0).wrap())
                    } else { el_none() })
            )
            .child(
                row().w_full().min_w(0.0).gap(8.0).items_center().flex_wrap()
                    .child(text("DEFAULT").font(label(k)).color(dim(k)))
                    .child(
                        Button::new(if s.auto_approve { "New sessions: Auto-safe" } else { "New sessions: Ask" })
                            .control_size(ControlSize::Small).variant(ButtonVariant::Outline)
                            .on_press(toggle_auto_approve).build(k).key("default-approval"),
                    )
                    .child(text(if s.auto_approve { "New sessions start in Auto-safe. Risky actions still prompt." } else { "New sessions start in Ask. Approval-gated actions prompt." }).font(k.ty.small).color(soft(k)).w_full().min_w(0.0).wrap()),
            ),
        SettingsTab::Timeouts => timeout_settings(s, k),
        SettingsTab::Web => web_search_settings(s, k),
        SettingsTab::Mcp => col().w_full().min_w(0.0).gap(8.0)
            .child(
                col().w_full().min_w(0.0).gap(4.0)
                    .padding(8.0).radius(8.0).fill(k.c.layer_01).border(1.0, k.c.border_base)
                    .child(
                        row().w_full().min_w(0.0).gap(8.0).items_center().flex_wrap()
                            .child(text("NEXUS").font(label(k)).color(dim(k)))
                            .child(
                                Button::new(if s.prefer_mcp_tools { "Nexus ON" } else { "Nexus OFF" })
                                    .control_size(ControlSize::Small)
                                    .variant(if s.prefer_mcp_tools { ButtonVariant::Contrast } else { ButtonVariant::Outline })
                                    .on_press(toggle_prefer_mcp_tools)
                                    .build(k)
                                    .key("nexus-settings")
                                    .w(92.0),
                            )
                            .child(text(if s.prefer_mcp_tools { "Active MCP equivalents take priority" } else { "Built-in tools take priority" }).font(k.ty.small).color(soft(k)).shrink()),
                    )
                    .child(text("Nexus mode inherits your current permission mode. When an enabled, active MCP server provides an equivalent tool, Maxx prefers the MCP tool over its built-in version.").font(k.ty.text_xsmall).color(soft(k)).w_full().min_w(0.0).wrap()),
            )
            .child(mcp_settings(s, k)),
    };

    col()
        .key("controls")
        .w_full()
        .min_w(0.0)
        .max_h(420.0)
        .padding(10.0)
        .gap(10.0)
        .radius(10.0)
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_base)
        .child(tabs)
        .child(col().w_full().min_w(0.0).max_h(340.0).scroll(ScrollSpec::default()).child(content))
}

fn edit_llm_idle(s: &mut State) -> &mut TextEdit { &mut s.llm_idle_edit }
fn edit_tool_timeout(s: &mut State) -> &mut TextEdit { &mut s.tool_timeout_edit }
fn edit_approval_timeout(s: &mut State) -> &mut TextEdit { &mut s.approval_timeout_edit }
fn edit_web_timeout(s: &mut State) -> &mut TextEdit { &mut s.web_timeout_edit }
fn edit_browser_timeout(s: &mut State) -> &mut TextEdit { &mut s.browser_timeout_edit }
fn edit_mcp_timeout(s: &mut State) -> &mut TextEdit { &mut s.mcp_timeout_edit }
fn edit_title_timeout(s: &mut State) -> &mut TextEdit { &mut s.title_timeout_edit }

fn ms_input(caption: &str, edit: &TextEdit, key: &str, on_edit: fn(&mut State) -> &mut TextEdit, k: &Kit) -> El {
    col().gap(3.0)
        .child(text(caption).font(label(k)).color(dim(k)).truncate_middle())
        .child(
            TextInput::new(edit)
                .label("ms")
                .placeholder("120000")
                .on_edit(on_edit)
                .on_submit(|s, _tx| save_timeouts(s))
                .build(k)
                .key(key)
                .w(92.0),
        )
}

fn timeout_settings(s: &State, k: &Kit) -> El {
    col().key("timeout-settings").w_full().min_w(0.0).gap(6.0)
        .padding(8.0)
        .radius(8.0)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
        .child(
            row().w_full().min_w(0.0).gap(8.0).items_center()
                .child(text("TIMEOUTS").font(label(k)).color(dim(k)))
                .child(text("ms · bounded").font(k.ty.small).color(soft(k)).truncate_middle().shrink())
                .child(row().grow(1.0))
                .child(
                    Button::new("Save").control_size(ControlSize::Small)
                        .variant(ButtonVariant::Outline)
                        .on_press(save_timeouts)
                        .build(k)
                        .key("save-timeouts")
                        .w(56.0),
                ),
        )
        .child(
            row().key("timeout-grid").w_full().min_w(0.0).gap(6.0).flex_wrap()
                .child(ms_input("LLM idle", &s.llm_idle_edit, "timeout-llm", edit_llm_idle, k))
                .child(ms_input("Tool default", &s.tool_timeout_edit, "timeout-tool", edit_tool_timeout, k))
                .child(ms_input("Approval", &s.approval_timeout_edit, "timeout-approval", edit_approval_timeout, k))
                .child(ms_input("Web", &s.web_timeout_edit, "timeout-web", edit_web_timeout, k))
                .child(ms_input("Browser", &s.browser_timeout_edit, "timeout-browser", edit_browser_timeout, k))
                .child(ms_input("MCP", &s.mcp_timeout_edit, "timeout-mcp", edit_mcp_timeout, k))
                .child(ms_input("Title", &s.title_timeout_edit, "timeout-title", edit_title_timeout, k)),
        )
        .child(
            row().w_full().min_w(0.0).gap(6.0).items_center()
                .child(text("OVERRIDES").font(label(k)).color(dim(k)))
                .child(
                    TextInput::new(&s.timeout_overrides_edit)
                        .label("Per-tool ms")
                        .placeholder("{\"repo_shell\":300000}")
                        .on_edit(|s: &mut State| &mut s.timeout_overrides_edit)
                        .on_submit(|s, _tx| save_timeouts(s))
                        .build(k)
                        .key("timeout-overrides")
                        .grow(1.0).min_w(0.0).shrink(),
                ),
        )
}

fn web_search_settings(s: &State, k: &Kit) -> El {
    col().key("web-search-settings").w_full().min_w(0.0).gap(6.0)
        .padding(8.0).radius(8.0).fill(k.c.layer_01).border(1.0, k.c.border_base)
        .child(
            row().w_full().min_w(0.0).gap(8.0).items_center().flex_wrap()
                .child(text("WEB SEARCH").font(label(k)).color(dim(k)))
                .child(text("keyless first, then configured/keyed").font(k.ty.small).color(soft(k)).shrink())
                .child(row().grow(1.0))
                .child(
                    Button::new(format!("Provider · {}", s.web_search_provider))
                        .control_size(ControlSize::Small).variant(ButtonVariant::Outline)
                        .on_press(cycle_web_search_provider).build(k).key("web-search-provider").w(170.0),
                )
                .child(
                    Button::new("Save").control_size(ControlSize::Small).variant(ButtonVariant::Outline)
                        .on_press(save_web_search).build(k).key("save-web-search").w(56.0),
                ),
        )
        .child(text("Auto tries built-in keyless providers first (DuckDuckGo, DDG Instant Answer, Mojeek, Wikipedia), then your configured SearXNG URL, then Brave Search API key if set.").font(k.ty.text_xsmall).color(soft(k)).w_full().min_w(0.0).wrap())
        .child(
            row().w_full().min_w(0.0).gap(6.0).flex_wrap().items_end()
                .child(col().gap(2.0).grow(1.0).min_w(220.0).shrink()
                    .child(text("SearXNG URL (keyless, optional)").font(label(k)).color(dim(k)))
                    .child(TextInput::new(&s.web_searxng_edit).label("SearXNG base URL").placeholder("https://searx.example").on_edit(|s: &mut State| &mut s.web_searxng_edit).on_submit(|s, _tx| save_web_search(s)).build(k).key("web-searxng-url").w_full()))
                .child(col().gap(2.0).grow(1.0).min_w(220.0).shrink()
                    .child(text(if s.web_has_brave_key { "Brave API key (stored)" } else { "Brave API key (optional, keyed)" }).font(label(k)).color(dim(k)))
                    .child(TextInput::new(&s.web_brave_key_edit).label("Brave API key").placeholder(if s.web_has_brave_key { "Stored · paste to replace" } else { "BSA..." }).secure().on_edit(|s: &mut State| &mut s.web_brave_key_edit).on_submit(|s, _tx| save_web_search(s)).build(k).key("web-brave-key").w_full())),
        )
}

fn mcp_settings(s: &State, k: &Kit) -> El {
    let mut builtin_list = col().key("mcp-builtin-list").w_full().min_w(0.0).gap(5.0);
    let mut custom_list = col().key("mcp-custom-list").w_full().min_w(0.0).gap(5.0);
    let mut builtin_count = 0usize;
    let mut custom_count = 0usize;

    for server in &s.mcp_servers {
        let id = server.id.clone();
        let remove_id = server.id.clone();
        let toggle_id = server.id.clone();
        let scopes = if server.permissions.is_empty() { "none".into() } else { server.permissions.join(", ") };
        let env_refs = if server.env_ref_keys.is_empty() { "none".into() } else { server.env_ref_keys.join(", ") };
        let title = if server.name.is_empty() { server.id.clone() } else { server.name.clone() };
        let (status_label, status_color) = if server.loading {
            ("Connecting…".to_string(), accent(k))
        } else if !server.enabled {
            ("Disabled".to_string(), dim(k))
        } else {
            match server.status.as_str() {
                "connected" => (format!("Connected · {} tools", server.tool_count), success(k)),
                "error" => ("Error".to_string(), danger(k)),
                "connecting" => ("Connecting…".to_string(), accent(k)),
                _ => ("Unknown".to_string(), dim(k)),
            }
        };
        let dot = if server.loading { accent(k) } else if !server.enabled { dim(k) } else if server.status == "connected" { success(k) } else if server.status == "error" { danger(k) } else { dim(k) };
        let btn_label = if server.loading { "…" } else if server.enabled { "Disable" } else { "Enable" };
        let mut card = col().key(format!("mcp-server-{}", server.id)).w_full().min_w(0.0).gap(3.0)
            .padding(8.0).radius(8.0).fill(k.c.layer_01).border(1.0, if server.status == "error" && server.enabled { danger(k) } else { k.c.border_base })
            .child(
                row().w_full().min_w(0.0).gap(6.0).items_center()
                    .child(el().size(7.0, 7.0).radius(4.0).fill(dot))
                    .child(text(title).font(k.ty.small_medium).color(ink(k)).truncate_middle().shrink())
                    .child(if server.builtin { process_badge("BUILT-IN".into(), accent(k), k.c.info.bg, accent(k), k) } else { el_none() })
                    .child(process_badge(status_label.clone(), status_color, k.c.layer_02, k.c.border_base, k))
                    .child(text(format!("{} {}", server.command, server.args.join(" "))).font(k.ty.mono).color(soft(k)).truncate_middle().shrink())
                    .child(row().grow(1.0))
                    .child(
                        Button::new(btn_label)
                            .control_size(ControlSize::Small).variant(ButtonVariant::Outline)
                            .disabled(server.loading)
                            .on_press(move |s: &mut State| toggle_mcp_server(s, toggle_id.clone()))
                            .build(k)
                            .key(format!("mcp-toggle-{}", id))
                            .w(64.0),
                    )
                    .child(if server.builtin {
                        el_none()
                    } else {
                        Button::new("×")
                            .control_size(ControlSize::Small).variant(ButtonVariant::Ghost)
                            .on_press(move |s: &mut State| remove_mcp_server(s, remove_id.clone()))
                            .build(k)
                            .key(format!("mcp-remove-{}", id))
                            .w(24.0)
                    }),
            );
        if !server.description.is_empty() {
            card = card.child(text(server.description.clone()).font(k.ty.text_xsmall).color(soft(k)).w_full().min_w(0.0).wrap());
        }
        card = card.child(text(format!("Scopes: {scopes} · Env refs: {env_refs}")).font(k.ty.text_xsmall).color(dim(k)).truncate_middle().min_w(0.0).shrink());
        if server.enabled && server.status == "error" && !server.error.is_empty() {
            card = card.child(text(format!("Error: {}", server.error)).font(k.ty.text_xsmall).color(danger(k)).w_full().min_w(0.0).wrap().max_lines(3).selectable(true));
        }
        if server.builtin { builtin_count += 1; builtin_list = builtin_list.child(card); }
        else { custom_count += 1; custom_list = custom_list.child(card); }
    }

    if builtin_count == 0 {
        builtin_list = builtin_list.child(text("No built-in MCPs.").font(k.ty.small).color(soft(k)));
    }
    if custom_count == 0 {
        custom_list = custom_list.child(text("No custom MCP servers yet. Add one below.").font(k.ty.small).color(soft(k)).w_full().min_w(0.0).wrap());
    }

    col().key("mcp-settings").w_full().min_w(0.0).gap(6.0)
        .padding(8.0).radius(8.0).fill(k.c.layer_01).border(1.0, k.c.border_base)
        .child(
            row().w_full().min_w(0.0).gap(8.0).items_center()
                .child(text("MCP SERVERS").font(label(k)).color(dim(k)))
                .child(text(format!("{:02} total", s.mcp_servers.len())).font(k.ty.small).color(soft(k)))
                .child(row().grow(1.0))
                .child(text("Env refs stay secret").font(k.ty.small).color(soft(k)).truncate_middle().shrink()),
        )
        .child(text("Built-in MCPs are curated defaults: disable/enable anytime, not removable. Custom MCPs are fully user-managed. Secrets go in env/.env; UI stores only env ref names.").font(k.ty.text_xsmall).color(soft(k)).w_full().min_w(0.0).wrap())
        .child(col().w_full().min_w(0.0).gap(4.0).child(text("BUILT-IN MCPs").font(label(k)).color(dim(k))).child(builtin_list))
        .child(col().w_full().min_w(0.0).gap(4.0).child(text("CUSTOM MCPs").font(label(k)).color(dim(k))).child(custom_list))
        .child(
            col().key("mcp-add").w_full().min_w(0.0).gap(6.0)
                .child(text("Add custom stdio MCP server").font(k.ty.small_medium).color(ink(k)))
                .child(
                    row().w_full().min_w(0.0).gap(6.0).flex_wrap()
                        .child(col().gap(2.0).w(110.0).child(text("Name").font(label(k)).color(dim(k))).child(TextInput::new(&s.mcp_name_edit).label("Server name").placeholder("odoo").on_edit(|s: &mut State| &mut s.mcp_name_edit).on_submit(|s, _tx| save_mcp_server(s)).build(k).key("mcp-name").w_full()))
                        .child(col().gap(2.0).grow(1.0).min_w(140.0).shrink().child(text("Command").font(label(k)).color(dim(k))).child(TextInput::new(&s.mcp_command_edit).label("Executable").placeholder("bun").on_edit(|s: &mut State| &mut s.mcp_command_edit).on_submit(|s, _tx| save_mcp_server(s)).build(k).key("mcp-command").w_full()))
                        .child(col().gap(2.0).grow(1.0).min_w(160.0).shrink().child(text("Args").font(label(k)).color(dim(k))).child(TextInput::new(&s.mcp_args_edit).label("Arguments").placeholder("run mcp/odoo.ts").on_edit(|s: &mut State| &mut s.mcp_args_edit).on_submit(|s, _tx| save_mcp_server(s)).build(k).key("mcp-args").w_full())),
                )
                .child(
                    row().w_full().min_w(0.0).gap(6.0).flex_wrap().items_end()
                        .child(col().gap(2.0).grow(1.0).min_w(160.0).shrink().child(text("Scopes (comma-separated)").font(label(k)).color(dim(k))).child(TextInput::new(&s.mcp_permissions_edit).label("Scopes").placeholder("repo:read,network").on_edit(|s: &mut State| &mut s.mcp_permissions_edit).on_submit(|s, _tx| save_mcp_server(s)).build(k).key("mcp-permissions").w_full()))
                        .child(col().gap(2.0).grow(1.0).min_w(180.0).shrink().child(text("Env refs (KEY=ENV_VAR)").font(label(k)).color(dim(k))).child(TextInput::new(&s.mcp_env_refs_edit).label("Env refs").placeholder("ODOO_TOKEN=ODOO_TOKEN").on_edit(|s: &mut State| &mut s.mcp_env_refs_edit).on_submit(|s, _tx| save_mcp_server(s)).build(k).key("mcp-env-refs").w_full()))
                        .child(Button::new("Add server").control_size(ControlSize::Small).variant(ButtonVariant::Contrast).on_press(save_mcp_server).build(k).key("mcp-add-server").w(88.0)),
                ),
        )
}

fn transcript(s: &State, k: &Kit) -> El {
    let mut inner = col()
        .key("transcript-inner")
        .w_full()
        .min_w(0.0)
        .max_w(900.0)
        .padding(20.0)
        .gap(14.0);

    if s.messages.is_empty() {
        let chip = |caption: &'static str| {
            row().padding(3.0).px(8.0).radius(6.0).fill(k.c.layer_01)
                .border(1.0, k.c.border_base)
                .child(text(caption.to_string()).font(label(k)).color(soft(k)))
        };
        inner = inner.child(
            col().key("empty").w_full().min_w(0.0).padding(28.0).gap(10.0)
                .radius(12.0)
                .fill(k.c.layer_02)
                .border(1.0, k.c.border_base)
                .child(el().w(30.0).h(3.0).radius(2.0).fill(accent(k)))
                .child(if let Some(logo) = &s.logo {
                    el().size(64.0, 64.0).radius(12.0).pixels_fit(logo.pixels(), SurfaceFit::Fit)
                } else {
                    el().size(64.0, 64.0).radius(12.0).fill(k.c.bg_contrast).center()
                        .child(text("M").font(title(k)).color(k.c.text_contrast))
                })
                .child(text("Maxx is ready.").font(title(k)).color(ink(k)))
                .child(text("I can read, search, and edit code in your project; run shell commands and manage long-running processes; search the web and fetch pages; work with databases, spreadsheets, and PDFs; and use browser, checkpoint, and configured MCP/Nexus tools when available.").font(k.ty.body).color(soft(k)).w_full().max_w(720.0).wrap())
                .child(
                    row().w_full().max_w(720.0).gap(6.0).flex_wrap()
                        .child(chip("Code & shell"))
                        .child(chip("Web search"))
                        .child(chip("DB · PDF · browser"))
                        .child(chip("MCP / Nexus")),
                )
                .child(text("Pick a project, choose an approval mode, then ask me to inspect, build, debug, or verify something.").font(k.ty.small).color(dim(k)).w_full().max_w(720.0).wrap()),
        );
    }
    let mut prev_role: Option<Role> = None;
    for (index, message) in s.messages.iter().enumerate() {
        let expanded = s.expanded_tools.contains(&message.id);
        inner = inner.child(message_view(s, message, index, prev_role, expanded, k));
        prev_role = Some(message.role);
    }

    col()
        .key("transcript")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::stick_bottom())
        .child(row().key("transcript-column").w_full().justify_center().child(inner))
}

fn surface_view(s: &State, message: &ChatMessage, k: &Kit) -> El {
    message.ui.as_ref()
        .map(|surface| crate::agent_ui::render(surface, s, k))
        .unwrap_or_else(el_none)
}

fn latest_ui(s: &State) -> Option<&Value> {
    s.messages.iter().rev().find_map(|message| message.ui.as_ref())
}

/// A compact MaxxUI launcher in the composer footer. This is always in the
/// user's field of view while typing, unlike an absolute card floating over the
/// transcript or the crowded status strip above it.
fn ui_chip(s: &State, k: &Kit) -> El {
    if s.show_ui_panel || latest_ui(s).is_none() || s.show_splash {
        return el_none();
    }
    let count = s.messages.iter().filter(|message| message.ui.is_some()).count();
    let accessible = if count == 1 { "MaxxUI, 1 surface".to_owned() } else { format!("MaxxUI, {count} surfaces") };
    let small_font = k.ty.text_xsmall_medium;
    let badge_fill = k.alpha(k.c.text_contrast, 0.15);
    let top = k.c.bg_contrast.mix(k.c.text_accent, 0.20);
    let bottom = k.c.bg_contrast.mix(k.c.text_accent, 0.05);
    // Hover/press fills replace the gradient, so they must stay opaque and keep
    // the contrast ink readable. An alpha overlay here turns the pill white and
    // hides the white label in the light theme.
    let hover = top.mix(k.c.white, 0.12);
    let pressed = bottom.mix(k.c.black, 0.18);
    Button::new(accessible)
        .label_with(move |font, ink| {
            row().gap(6.0).items_center()
                .child(icon(&UI_ICON, 12.0).color(ink))
                .child(text("MaxxUI").font(font).color(ink))
                .child(
                    row().h(15.0).px(4.0).radius(8.0).fill(badge_fill).items_center()
                        .child(text(count.to_string()).font(small_font).color(ink)),
                )
        })
        .control_size(ControlSize::Small)
        .variant(ButtonVariant::Contrast)
        .help("Open the newest MaxxUI surface")
        .on_press(toggle_ui_panel)
        .build(k)
        .key("ui-chip")
        .h(26.0)
        .px(10.0)
        .radius(13.0)
        .gradient(top, bottom)
        .border_gradient(1.0, k.alpha(k.c.white, 0.38), k.alpha(k.c.black, 0.28))
        .shadow(8.0, 18.0, k.alpha(k.c.black, 0.30))
        .shadow(1.0, 4.0, k.alpha(k.c.black, 0.20))
        .hover_fill(hover)
        .press_fill(pressed)
        .press_scale(0.98)
}

/// A persistent inspector for the newest surface. The toolbar's UI button stays
/// visible while the transcript scrolls, so a dashboard is never lost above the
/// composer.
fn ui_panel(s: &State, k: &Kit) -> El {
    let Some(surface) = latest_ui(s) else {
        return col()
            .key("ui-panel")
            .w_full()
            .h_full()
            .padding(16.0)
            .child(text("No MaxxUI surface in this session.").font(k.ty.small).color(dim(k)));
    };
    let title = surface.get("title").and_then(Value::as_str).unwrap_or("MaxxUI");
    col()
        .key("ui-panel")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(12.0)
        .gap(10.0)
        .child(
            row().w_full().min_w(0.0).gap(8.0).items_center()
                .child(el().size(7.0, 7.0).radius(4.0).fill(accent(k)))
                .child(text("MAXX UI").font(label(k)).color(dim(k)))
                .child(text(title.to_owned()).font(k.ty.small_medium).color(ink(k)).truncate_middle().grow(1.0).min_w(0.0))
                .child(
                    Button::new("Close")
                        .control_size(ControlSize::Small)
                        .variant(ButtonVariant::Ghost)
                        .on_press(|s: &mut State| s.show_ui_panel = false)
                        .build(k)
                        .key("ui-panel-close")
                        .w(56.0),
                ),
        )
        .child(
            col().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default())
                .child(crate::agent_ui::render(surface, s, k)),
        )
}

fn message_view(s: &State, message: &ChatMessage, index: usize, prev: Option<Role>, expanded: bool, k: &Kit) -> El {
    let key = format!("msg-{index}");
    let grouped_agent = matches!(prev, Some(Role::Assistant | Role::Tool));
    match message.role {
        Role::User => row()
            .key(key)
            .w_full()
            .justify_end()
            .child(
                col().key("user-bubble").max_w(660.0).min_w(0.0).shrink().padding(12.0).gap(5.0)
                    .radius(8.0)
                    .fill(k.c.layer_02)
                    .border(1.0, k.c.border_base)
                    .child(text("YOU").font(label(k)).color(dim(k)))
                    .child(text(message.text.clone()).font(k.ty.body).color(ink(k)).wrap().min_w(0.0).shrink()),
            ),
        Role::Assistant => {
            let content = col().grow(1.0).min_w(0.0).shrink().gap(4.0)
                .child(Markdown::new(message.text.clone()).streaming(message.streaming).style(markdown_style(k)).build(k))
                .child(if message.streaming { text("▍").font(k.ty.body).color(accent(k)) } else { el_none() })
                .child(surface_view(s, message, k));
            if grouped_agent {
                row()
                    .key(key)
                    .w_full()
                    .min_w(0.0)
                    .pl(37.0)
                    .gap(10.0)
                    .child(el().w(2.0).h_full().min_h(18.0).radius(1.0).fill(k.c.border_base))
                    .child(content)
            } else {
                row()
                    .key(key)
                    .w_full()
                    .min_w(0.0)
                    .gap(11.0)
                    .child(
                        el().size(26.0, 26.0).radius(7.0).fill(k.c.bg_contrast).center()
                            .child(text("M").font(k.ty.small_medium).color(k.c.text_contrast)),
                    )
                    .child(
                        col().grow(1.0).min_w(0.0).shrink().gap(4.0)
                            .child(text("MAXX").font(label(k)).color(dim(k)))
                            .child(Markdown::new(message.text.clone()).streaming(message.streaming).style(markdown_style(k)).build(k))
                            .child(if message.streaming { text("▍").font(k.ty.body).color(accent(k)) } else { el_none() })
                            .child(surface_view(s, message, k)),
                    )
            }
        }
        Role::Tool => {
            let failed = message.error.is_some();
            let running = message.running && !failed;
            let tone = if failed { danger(k) } else if running { accent(k) } else { success(k) };
            let status = if failed { "FAILED" } else if running { "WORKING" } else { "OK" };
            let toggle_id = message.id.clone();
            let chevron = if expanded { "▾" } else { "▸" };
            let detail_hint = if expanded { "Hide details" } else { "Show details" };
            let mut card = col()
                .key(key)
                .w_full()
                .min_w(0.0)
                .gap(6.0)
                .padding(11.0)
                .radius(8.0)
                .fill(k.c.layer_02)
                .border(1.0, if expanded { k.c.border_strong } else { k.c.border_base })
                .child(
                    row().w_full().min_w(0.0).gap(8.0).items_center()
                        .padding(4.0)
                        .radius(6.0)
                        .fill(k.c.layer_01)
                        .border(1.0, k.c.border_base)
                        .on_press(move |s: &mut State| toggle_tool_expanded(s, toggle_id.clone()))
                        .child(text(chevron).font(k.ty.body).color(accent(k)).w(14.0))
                        .child(el().size(6.0, 6.0).radius(3.0).fill(tone))
                        .child(text("TOOL").font(label(k)).color(dim(k)))
                        .child(text(tool_label(&message.name)).font(k.ty.small_medium).color(ink(k)).truncate_middle().shrink())
                        .child(row().grow(1.0))
                        .child(text(detail_hint).font(label(k)).color(dim(k)))
                        .child(text(status).font(label(k)).color(tone)),
                )
                .child(
                    text(tool_args_label(&message.name, &message.args))
                        .font(k.ty.small_medium).color(ink(k))
                        .wrap().max_lines(if expanded { 6 } else { 2 }).min_w(0.0).shrink().selectable(true),
                );

            if let Some(error) = &message.error {
                card = card.child(
                    text(error.clone()).font(k.ty.small).color(tone)
                        .wrap().max_lines(if expanded { 20 } else { 3 }).min_w(0.0).shrink().selectable(true),
                );
            } else if running {
                card = card.child(
                    text("Working - waiting for the tool to finish...")
                        .font(k.ty.small).color(tone)
                        .wrap().max_lines(2).min_w(0.0).shrink(),
                );
            } else {
                card = card.child(
                    text(tool_result_label(&message.name, message.result.as_ref()))
                        .font(k.ty.small).color(soft(k))
                        .wrap().max_lines(if expanded { 12 } else { 3 }).min_w(0.0).shrink().selectable(true),
                );
            }

            if expanded {
                let args_pretty = readable_json(&message.args);
                card = card.child(
                    col().w_full().min_w(0.0).gap(4.0)
                        .child(text("ARGS").font(label(k)).color(dim(k)))
                        .child(
                            text(args_pretty).font(k.ty.mono).color(soft(k))
                                .w_full().min_w(0.0).wrap().max_lines(40).selectable(true),
                        ),
                );
                if let Some(result) = &message.result {
                    let result_pretty = readable_json(result);
                    card = card.child(
                        col().w_full().min_w(0.0).gap(4.0)
                            .child(text("RESULT").font(label(k)).color(dim(k)))
                            .child(
                                text(result_pretty).font(k.ty.mono).color(ink(k))
                                    .w_full().min_w(0.0).wrap().max_lines(60).selectable(true),
                            ),
                    );
                }
                if let Some(error) = &message.error {
                    card = card.child(
                        col().w_full().min_w(0.0).gap(4.0)
                            .child(text("ERROR").font(label(k)).color(danger(k)))
                            .child(
                                text(error.clone()).font(k.ty.mono).color(danger(k))
                                    .w_full().min_w(0.0).wrap().max_lines(20).selectable(true),
                            ),
                    );
                }
            }

            if let Some(diff) = message.diff.clone() {
                card = card.child(
                    Button::new(format!("View diff · {}", diff.path))
                        .control_size(ControlSize::Small)
                        .variant(ButtonVariant::Outline)
                        .on_press(move |s: &mut State| crate::state::open_diff(s, &diff))
                        .build(k)
                        .key(format!("diff-{index}")),
                );
            }
            card
        }
    }
}

fn readable_json(value: &Value) -> String {
    fn write_value(value: &Value, indent: usize, out: &mut String) {
        let pad = "  ".repeat(indent);
        match value {
            Value::Null => out.push_str("null"),
            Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Value::Number(n) => out.push_str(&n.to_string()),
            Value::String(s) => {
                if s.contains('\n') {
                    out.push_str("|\n");
                    let block_pad = "  ".repeat(indent + 1);
                    for line in s.lines() {
                        out.push_str(&block_pad);
                        out.push_str(line);
                        out.push('\n');
                    }
                    if out.ends_with('\n') {
                        out.pop();
                    }
                } else {
                    out.push_str(s);
                }
            }
            Value::Array(items) => {
                if items.is_empty() {
                    out.push_str("[]");
                    return;
                }
                for (i, item) in items.iter().enumerate() {
                    if i > 0 { out.push('\n'); }
                    out.push_str(&pad);
                    out.push_str("- ");
                    match item {
                        Value::Object(_) | Value::Array(_) => {
                            out.push('\n');
                            write_value(item, indent + 1, out);
                        }
                        Value::String(s) if s.contains('\n') => {
                            out.push_str("|\n");
                            let block_pad = "  ".repeat(indent + 2);
                            for line in s.lines() {
                                out.push_str(&block_pad);
                                out.push_str(line);
                                out.push('\n');
                            }
                            if out.ends_with('\n') { out.pop(); }
                        }
                        _ => write_value(item, 0, out),
                    }
                }
            }
            Value::Object(map) => {
                if map.is_empty() {
                    out.push_str("{}");
                    return;
                }
                for (i, (k, v)) in map.iter().enumerate() {
                    if i > 0 { out.push('\n'); }
                    out.push_str(&pad);
                    out.push_str(k);
                    out.push(':');
                    match v {
                        Value::Object(_) | Value::Array(_) => {
                            out.push('\n');
                            write_value(v, indent + 1, out);
                        }
                        Value::String(s) if s.contains('\n') => {
                            out.push_str(" |\n");
                            let block_pad = "  ".repeat(indent + 1);
                            for line in s.lines() {
                                out.push_str(&block_pad);
                                out.push_str(line);
                                out.push('\n');
                            }
                            if out.ends_with('\n') { out.pop(); }
                        }
                        _ => {
                            out.push(' ');
                            write_value(v, 0, out);
                        }
                    }
                }
            }
        }
    }
    let mut out = String::new();
    write_value(value, 0, &mut out);
    if out.len() > 24_000 {
        let mut end = 24_000;
        while end > 0 && !out.is_char_boundary(end) { end -= 1; }
        out.truncate(end);
        out.push_str("\n… [truncated]");
    }
    out
}

fn field(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or("").to_owned()
}

fn bool_value_key(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn short(value: &str, max: usize) -> String {
    let mut out: String = value.chars().take(max).collect();
    if value.chars().count() > max {
        out.push('…');
    }
    out
}

fn field_count(value: &Value, key: &str) -> usize {
    value.get(key).and_then(Value::as_array).map_or(0, Vec::len)
}

fn number_field(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).or_else(|| value.get(key).and_then(Value::as_i64).and_then(|n| u64::try_from(n).ok())).unwrap_or(0)
}

/// A one-line, human description of the call. Raw JSON never appears in the chat.
fn tool_args_label(name: &str, args: &Value) -> String {
    match name {
        "repo_read_file" => format!("Read {}", field(args, "path")),
        "repo_list_dir" => {
            let path = field(args, "path");
            format!("List {}", if path.is_empty() { "." } else { &path })
        }
        "repo_search" => {
            let query = field(args, "query");
            let path = field(args, "path");
            if path.is_empty() { format!("Search “{query}”") } else { format!("Search “{query}” in {path}") }
        }
        "repo_glob" => {
            let path = field(args, "path");
            if path.is_empty() { format!("Glob {}", short(&field(args, "pattern"), 120)) } else { format!("Glob {} in {}", short(&field(args, "pattern"), 120), path) }
        }
        "repo_grep" => {
            let glob = field(args, "glob");
            if glob.is_empty() { format!("Grep “{}”", short(&field(args, "pattern"), 100)) } else { format!("Grep “{}” in {}", short(&field(args, "pattern"), 100), glob) }
        }
        "repo_read_many" => format!("Read {} files", field_count(args, "paths")),
        "repo_write_file" => format!("Write {}", field(args, "path")),
        "repo_edit_file" => format!("Edit {}", field(args, "path")),
        "repo_patch" => format!("Patch {} file{}", field_count(args, "edits"), if field_count(args, "edits") == 1 { "" } else { "s" }),
        "repo_move" => format!("Move {} → {}", field(args, "from"), field(args, "to")),
        "repo_delete" => format!("Delete {}", field(args, "path")),
        "repo_shell" => format!("Run {}", short(&field(args, "command"), 140)),
        "task_run" => {
            let extra = field_count(args, "args");
            if extra == 0 { format!("Run task {}", field(args, "task")) } else { format!("Run task {} (+{extra} args)", field(args, "task")) }
        }
        "code_diagnostics" => {
            let command = field(args, "command");
            if command.is_empty() { "Run diagnostics".into() } else { format!("Diagnose: {}", short(&command, 120)) }
        }
        "repo_git_status" => "Git status".into(),
        "repo_git_diff" => "Git diff".into(),
        "git_log" => {
            let branch = field(args, "branch");
            if branch.is_empty() { "Git log".into() } else { format!("Git log {}", branch) }
        }
        "plan_update" => format!("Plan {}", if field(args, "action").is_empty() { "save".into() } else { field(args, "action") }),
        "web_search" => format!("Search web “{}”", short(&field(args, "query"), 100)),
        "web_fetch" => format!("Fetch {}", short(&field(args, "url"), 140)),
        "db_schema" => format!("Inspect database {}", field(args, "path")),
        "db_query" | "db_explain" => format!("{} {}", if name == "db_explain" { "Explain" } else { "Query" }, short(&field(args, "sql"), 120)),
        "db_execute" => format!("Execute SQL on {}", field(args, "path")),
        "db_migrate_status" => format!("Migration status for {}", field(args, "path")),
        "browser_open" => format!("Open {}", short(&field(args, "url"), 140)),
        "browser_snapshot" => {
            let selector = field(args, "selector");
            if selector.is_empty() { "Snapshot page".into() } else { format!("Snapshot {}", selector) }
        }
        "browser_click" => {
            let target = field(args, "selector");
            if target.is_empty() { format!("Click “{}”", short(&field(args, "text"), 100)) } else { format!("Click {}", target) }
        }
        "browser_type" => format!("Type into {}", field(args, "selector")),
        "browser_screenshot" => format!("Screenshot {}", field(args, "path")),
        "browser_console" | "browser_network" => if name == "browser_console" { "Browser console".into() } else { "Browser network".into() },
        "browser_assert" => "Assert page state".into(),
        "browser_close" => "Close browser".into(),
        "verify_change" => {
            let task = field(args, "task");
            if task.is_empty() { "Verify changes".into() } else { format!("Verify changes + task {task}") }
        }
        "checkpoint" => format!("Checkpoint {}", if field(args, "action").is_empty() { "save".into() } else { field(args, "action") }),
        "process_start" => format!("Start background {}", short(&field(args, "command"), 120)),
        "process_list" => if bool_value_key(args, "all") { "List all background processes".into() } else { "List this session's processes".into() },
        "process_logs" => format!("Tail process {}", short(&field(args, "processId"), 18)),
        "process_wait" => format!("Wait for process {}", short(&field(args, "processId"), 18)),
        "process_stop" => format!("Stop process {}", short(&field(args, "processId"), 18)),
        "process_restart" => format!("Restart process {}", short(&field(args, "processId"), 18)),
        _ if name.starts_with("mcp_") => format!("Call MCP tool {}", short(&name[4..].replace('_', " "), 80)),
        _ => tool_label(name),
    }
}

fn tool_result_label(name: &str, result: Option<&Value>) -> String {
    let Some(result) = result else { return "No result".into() };
    match name {
        "repo_read_file" => {
            let bytes = result.get("bytes").and_then(Value::as_u64).unwrap_or(0);
            let path = field(result, "path");
            if path.is_empty() { format!("Read {bytes} bytes") } else { format!("Read {bytes} bytes from {path}") }
        }
        "repo_list_dir" => {
            let count = result.get("entries").and_then(Value::as_array).map_or(0, Vec::len);
            let path = field(result, "path");
            if path.is_empty() { format!("{count} entries in workspace") } else { format!("{count} entries in {path}") }
        }
        "repo_search" => {
            let count = result.get("count").and_then(Value::as_u64).unwrap_or(0);
            format!("{count} match{} for “{}”", if count == 1 { "" } else { "es" }, field(result, "query"))
        }
        "repo_glob" => format!("{} file{} matched {}", number_field(result, "count"), if number_field(result, "count") == 1 { "" } else { "s" }, field(result, "pattern")),
        "repo_grep" => format!("{} match{} for “{}”", number_field(result, "count"), if number_field(result, "count") == 1 { "" } else { "es" }, short(&field(result, "pattern"), 100)),
        "repo_read_many" => format!("Read {} file{} ({} bytes)", number_field(result, "count"), if number_field(result, "count") == 1 { "" } else { "s" }, number_field(result, "bytes")),
        "repo_patch" => format!("Patched {} file{}", number_field(result, "count"), if number_field(result, "count") == 1 { "" } else { "s" }),
        "repo_move" => format!("Moved {} → {}", field(result, "from"), field(result, "to")),
        "repo_delete" => format!("Deleted {}", field(result, "deleted")),
        "repo_write_file" | "repo_edit_file" => format!("Saved {}", field(result, "path")),
        "repo_shell" | "repo_git_status" | "repo_git_diff" | "git_log" => {
            let output = field(result, "output");
            if output.trim().is_empty() { "No output".into() } else { short(&output.lines().take(3).collect::<Vec<_>>().join("\n"), 180) }
        }
        "task_run" => format!("Task {} exited {}", field(result, "task"), number_field(result, "exitCode")),
        "code_diagnostics" => {
            let errors = number_field(result, "errors");
            let warnings = number_field(result, "warnings");
            format!("Diagnostics: {errors} error{}, {warnings} warning{}", if errors == 1 { "" } else { "s" }, if warnings == 1 { "" } else { "s" })
        }
        "plan_update" => format!("Plan saved at {}", field(result, "path")),
        "web_search" => format!("{} result{} via {}", number_field(result, "count"), if number_field(result, "count") == 1 { "" } else { "s" }, field(result, "engine")),
        "web_fetch" => {
            let title = field(result, "title");
            if title.is_empty() { format!("Fetched {}", short(&field(result, "url"), 140)) } else { format!("Fetched “{}”", short(&title, 140)) }
        }
        "db_schema" => format!("{} table{} in {}", field_count(result, "tables"), if field_count(result, "tables") == 1 { "" } else { "s" }, field(result, "path")),
        "db_query" => format!("{} row{} returned in {} ms", number_field(result, "count"), if number_field(result, "count") == 1 { "" } else { "s" }, number_field(result, "durationMs")),
        "db_explain" => format!("{} plan step{}", field_count(result, "plan"), if field_count(result, "plan") == 1 { "" } else { "s" }),
        "db_execute" => format!("{} row{} changed in {}", number_field(result, "changes"), if field(result, "changes") == "1" { "" } else { "s" }, field(result, "path")),
        "db_migrate_status" => format!("{} pending migration{}", field_count(result, "pending"), if field_count(result, "pending") == 1 { "" } else { "s" }),
        "browser_open" => format!("Opened {}", short(&field(result, "url"), 140)),
        "browser_snapshot" => format!("Snapshot: {} interactive element{}", field_count(result, "elements"), if field_count(result, "elements") == 1 { "" } else { "s" }),
        "browser_click" => format!("Clicked {}", short(&field(&result.get("clicked").cloned().unwrap_or_default(), "text"), 140)),
        "browser_type" => format!("Typed {} characters", number_field(&result.get("typed").cloned().unwrap_or_default(), "length")),
        "browser_screenshot" => format!("Screenshot saved to {}", field(result, "path")),
        "browser_console" => format!("{} console entries", number_field(result, "count")),
        "browser_network" => format!("{} network requests", number_field(result, "count")),
        "browser_assert" => format!("Assertion {}", if result.get("pass").and_then(Value::as_bool).unwrap_or(false) { "passed" } else { "failed" }),
        "browser_close" => "Browser closed".into(),
        "verify_change" => short(&field(result, "verdict"), 180),
        "checkpoint" => format!("Checkpoint {} saved ({} message{})", field(result, "name"), number_field(result, "messages"), if number_field(result, "messages") == 1 { "" } else { "s" }),
        "process_start" => {
            let url = field(result, "url");
            format!(
                "Started {} · PID {}{}",
                field(result, "name"),
                number_field(result, "pid"),
                if url.is_empty() { String::new() } else { format!(" · {url}") },
            )
        }
        "process_list" => format!("{} process{} tracked", number_field(result, "count"), if number_field(result, "count") == 1 { "" } else { "es" }),
        "process_logs" => format!("Read {} log lines", field_count(result, "lines")),
        "process_wait" => format!("Process {} is {}", field(result, "name"), field(result, "status")),
        "process_stop" => format!("Stopped process {}", field(result, "name")),
        "process_restart" => format!("Restarted {} · PID {}", field(result, "name"), number_field(result, "pid")),
        _ if name.starts_with("mcp_") => short(&field(result, "text"), 180),
        // Unknown tools still get a sentence, never a blob of JSON in the chat.
        _ => "Completed".into(),
    }
}

/// Compact gate with the actions pinned inside the card. Long text truncates instead of
/// pushing the buttons out of view; the full string stays in accessibility/copy data.
fn approvals(s: &State, k: &Kit) -> El {
    if s.approvals.is_empty() {
        return el_none();
    }
    // Same width as the diagnostics card, so gates and errors line up in the centre column.
    let mut list = col().key("approvals").w_full().min_w(0.0).max_w(760.0).gap(6.0);

    for (index, approval) in s.approvals.iter().enumerate() {
        let danger_gate = approval.dangerous;
        let tone = if danger_gate { danger(k) } else { accent(k) };
        list = list.child(
            col().key(format!("approval-{index}")).w_full().min_w(0.0).max_w(760.0)
                .padding(12.0).gap(8.0)
                .radius(10.0)
                .fill(k.c.layer_03)
                .border(1.0, tone)
                .child(
                    row().w_full().min_w(0.0).gap(8.0).items_center()
                        .child(el().size(8.0, 8.0).radius(4.0).fill(tone))
                        .child(
                            text(if danger_gate { "DANGEROUS COMMAND" } else { "PERMISSION REQUIRED" })
                                .font(label(k)).color(tone),
                        )
                        .child(text(tool_label(&approval.tool)).font(k.ty.small_medium).color(ink(k)).truncate_middle().shrink())
                        .child(row().grow(1.0))
                        .child(process_badge(format!("timeout {}", elapsed(s.timeouts.approval_wait_ms)), dim(k), k.c.layer_02, k.c.border_base, k))
                        .child(text("APPROVAL GATE").font(label(k)).color(dim(k))),
                )
                .child(
                    text(approval.reason.clone()).font(k.ty.small_medium).color(ink(k))
                        .w_full().min_w(0.0).truncate_middle().selectable(true),
                )
                .child(
                    text(approval.preview.clone()).font(k.ty.mono).color(soft(k))
                        .w_full().min_w(0.0).truncate_middle().selectable(true),
                )
                .child(
                    row().w_full().min_w(0.0).gap(8.0).items_center().justify_end()
                        .child(
                            Button::new("Deny").variant(ButtonVariant::Danger).control_size(ControlSize::Small)
                                .on_press(move |s: &mut State| answer_approval(s, index, false, false))
                                .build(k).key(format!("deny-{index}")).w(64.0),
                        )
                        .child(if danger_gate { el_none() } else {
                            Button::new("Always").control_size(ControlSize::Small)
                                .variant(ButtonVariant::Outline)
                                .on_press(move |s: &mut State| answer_approval(s, index, true, true))
                                .build(k).key(format!("approve-always-{index}")).w(72.0)
                        })
                        .child(
                            Button::new("Approve").variant(ButtonVariant::Contrast).control_size(ControlSize::Small)
                                .on_press(move |s: &mut State| answer_approval(s, index, true, false))
                                .build(k).key(format!("approve-{index}")).w(84.0),
                        ),
                ),
        );
    }
    row().key("approvals-dock").w_full().min_w(0.0).justify_center().px(20.0).pb(8.0)
        .child(list)
}

fn diagnostics(s: &State, k: &Kit) -> El {
    if !s.show_diagnostics {
        return el_none();
    }
    let count = s.diagnostics.len();
    let mut list = col().key("diagnostics-list").w_full().min_w(0.0).gap(0.0).max_h(sc(220.0, k)).scroll(ScrollSpec::default());
    if count == 0 {
        list = list.child(text("No diagnostics yet.").font(k.ty.small).color(dim(k)).px(2.0).py(4.0));
    } else {
        for (i, entry) in s.diagnostics.iter().rev().take(100).enumerate() {
            let copy_text = format!("[{}] {}", entry.ts, entry.message);
            if i > 0 {
                list = list.child(el().key(format!("diag-div-{i}")).w_full().h(1.0).fill(k.c.border_base));
            }
            list = list.child(
                row()
                    .key(format!("diag-{i}"))
                    .w_full()
                    .min_w(0.0)
                    .gap(8.0)
                    .items_start()
                    .py(5.0)
                    .child(text(entry.ts.clone()).font(k.ty.text_xsmall).color(dim(k)).w(sc(72.0, k)).shrink())
                    .child(
                        text(entry.message.clone())
                            .font(k.ty.small)
                            .color(ink(k))
                            .grow(1.0)
                            .min_w(0.0)
                            .wrap()
                            .selectable(true),
                    )
                    .child(
                        Button::new("Copy")
                            .control_size(ControlSize::Small)
                            .variant(ButtonVariant::Ghost)
                            .on_press_tx(move |s: &mut State, tx| {
                                tx.copy(copy_text.clone());
                                s.status = "Diagnostic copied".into();
                            })
                            .build(k)
                            .key(format!("diag-copy-{i}"))
                            .w(44.0),
                    ),
            );
        }
    }
    row()
        .key("diagnostics-dock")
        .w_full()
        .min_w(0.0)
        .justify_center()
        .px(20.0)
        .pb(8.0)
        .child(
            col()
                .key("diagnostics")
                .w_full()
                .min_w(0.0)
                .max_w(760.0)
                .padding(10.0)
                .gap(6.0)
                .radius(8.0)
                .fill(k.c.layer_03)
                .border(1.0, danger(k))
                .child(
                    row().key("diagnostics-header").w_full().min_w(0.0).gap(8.0).items_center()
                        .child(text("DIAGNOSTICS").font(label(k)).color(danger(k)))
                        .child(process_badge(format!("{count}"), danger(k), k.c.danger.bg, danger(k), k))
                        .child(row().grow(1.0))
                        .child(
                            Button::new("Copy all").control_size(ControlSize::Small)
                                .on_press_tx(|s: &mut State, tx| {
                                    tx.copy(diagnostics_text(s));
                                    s.status = "Diagnostics copied".into();
                                })
                                .build(k).key("copy-diagnostics").w(68.0),
                        )
                        .child(
                            Button::new("Clear").control_size(ControlSize::Small).variant(ButtonVariant::Ghost)
                                .on_press(clear_diagnostics).build(k).key("clear-diagnostics").w(52.0),
                        )
                        .child(
                            Button::new("×").control_size(ControlSize::Small).variant(ButtonVariant::Ghost)
                                .on_press(|s: &mut State| s.show_diagnostics = false).build(k).key("close-diagnostics").w(28.0),
                        ),
                )
                .child(list),
        )
}

fn elapsed(ms: u64) -> String {
    if ms < 60_000 { format!("{}s", ms / 1_000) }
    else if ms < 3_600_000 { format!("{}m {}s", ms / 60_000, (ms % 60_000) / 1_000) }
    else { format!("{}h {}m", ms / 3_600_000, (ms % 3_600_000) / 60_000) }
}

fn process_badge(text_value: String, fg: Color, bg: Color, border: Color, k: &Kit) -> El {
    row().h(sc(18.0, k)).px(sc(6.0, k)).radius(sc(9.0, k)).items_center()
        .fill(bg).border(1.0, border)
        .child(text(text_value).font(k.ty.text_xsmall_medium).color(fg))
}

fn process_card(process: &ProcessInfo, expanded: bool, k: &Kit) -> El {
    let stop_id = process.id.clone();
    let restart_id = process.id.clone();
    let remove_id = process.id.clone();
    let toggle_id = process.id.clone();
    let refresh_id = process.id.clone();
    let copy_id = process.id.clone();
    let copy_url = process.url.clone();
    let running = process.status == "running";
    let failed = !running && process.exit_code.unwrap_or(0) != 0;
    let tone = if running { success(k) } else if failed { danger(k) } else { dim(k) };
    let name = if process.name.is_empty() { process.command.clone() } else { process.name.clone() };
    let status_label = if running { "RUNNING".to_string() } else if let Some(code) = process.exit_code { format!("EXIT {code}") } else { process.status.to_uppercase() };

    let mut badges = row().w_full().min_w(0.0).gap(4.0).items_center().flex_wrap()
        .child(process_badge(status_label, tone, if running { k.c.success.bg } else if failed { k.c.danger.bg } else { k.c.layer_01 }, tone, k))
        .child(process_badge(format!("PID {}", process.pid), soft(k), k.c.layer_01, k.c.border_base, k))
        .child(process_badge(elapsed(process.elapsed_ms), soft(k), k.c.layer_01, k.c.border_base, k));
    if !process.url.is_empty() {
        badges = badges.child(process_badge("URL".into(), accent(k), k.c.info.bg, accent(k), k));
    }

    let action_btn = if running {
        Button::new("Stop").control_size(ControlSize::Small)
            .variant(ButtonVariant::Danger)
            .on_press(move |s: &mut State| stop_process(s, stop_id.clone()))
            .build(k)
            .key(format!("process-stop-{}", process.id))
            .w(46.0)
    } else {
        Button::new("Remove").control_size(ControlSize::Small)
            .variant(ButtonVariant::Outline)
            .on_press(move |s: &mut State| remove_process(s, remove_id.clone()))
            .build(k)
            .key(format!("process-remove-{}", process.id))
            .w(62.0)
    };

    let tail = process.tail.trim();
    let preview = if tail.is_empty() {
        "No output yet.".to_string()
    } else {
        let lines: Vec<&str> = tail.lines().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
        lines.join("\n")
    };
    let log_h = if expanded { sc(180.0, k) } else { sc(44.0, k) };
    let log_body = col().key(format!("process-logs-{}", process.id))
        .w_full().min_w(0.0).h(log_h).min_h(0.0)
        .padding(7.0).radius(6.0)
        .fill(k.c.layer_01).border(1.0, k.c.border_base)
        .scroll(if expanded { ScrollSpec::stick_bottom() } else { ScrollSpec::default() })
        .child(
            text(if expanded { process.tail.clone() } else { preview })
                .font(k.ty.mono)
                .color(if tail.is_empty() { dim(k) } else { ink(k) })
                .w_full().min_w(0.0).wrap().selectable(true),
        );

    let mut card = col().key(format!("process-{}", process.id)).w_full().min_w(0.0).gap(6.0)
        .padding(8.0)
        .radius(8.0)
        .fill(k.c.layer_02)
        .border(1.0, if running { k.c.border_strong } else { k.c.border_base })
        .child(
            row().w_full().min_w(0.0).gap(6.0).items_center()
                .child(el().size(7.0, 7.0).radius(4.0).fill(tone))
                .child(text(name).font(k.ty.small_medium).color(ink(k)).truncate_middle().shrink())
                .child(row().grow(1.0))
                .child(
                    Button::new(if expanded { "Hide logs" } else { "Logs" })
                        .control_size(ControlSize::Small)
                        .variant(ButtonVariant::Ghost)
                        .on_press(move |s: &mut State| {
                            let opening = !s.expanded_processes.contains(&toggle_id);
                            toggle_process_expanded(s, toggle_id.clone());
                            if opening { refresh_process_logs(s, toggle_id.clone()); }
                        })
                        .build(k)
                        .key(format!("process-toggle-{}", process.id))
                        .w(if expanded { 72.0 } else { 50.0 }),
                )
                .child(
                    Button::new("Restart").control_size(ControlSize::Small)
                        .variant(ButtonVariant::Outline)
                        .on_press(move |s: &mut State| restart_process(s, restart_id.clone()))
                        .build(k)
                        .key(format!("process-restart-{}", process.id))
                        .w(58.0),
                )
                .child(action_btn),
        )
        .child(badges)
        .child(
            text(process.command.clone()).font(k.ty.mono).color(soft(k))
                .w_full().min_w(0.0).truncate_middle().selectable(true),
        );

    if !process.url.is_empty() {
        card = card.child(
            row().w_full().min_w(0.0).gap(6.0).items_center()
                .child(text(process.url.clone()).font(k.ty.text_xsmall).color(accent(k)).truncate_middle().shrink().selectable(true))
                .child(row().grow(1.0))
                .child(
                    Button::new("Copy URL").control_size(ControlSize::Small)
                        .variant(ButtonVariant::Ghost)
                        .on_press_tx(move |_s: &mut State, tx| tx.copy(copy_url.clone()))
                        .build(k)
                        .key(format!("process-url-copy-{}", process.id))
                        .w(66.0),
                ),
        );
    }

    card = card.child(log_body);
    if expanded {
        card = card.child(
            row().w_full().min_w(0.0).gap(6.0).items_center()
                .child(text(process.cwd.clone()).font(k.ty.text_xsmall).color(dim(k)).truncate_middle().shrink())
                .child(row().grow(1.0))
                .child(
                    Button::new("Refresh").control_size(ControlSize::Small)
                        .variant(ButtonVariant::Ghost)
                        .on_press(move |s: &mut State| refresh_process_logs(s, refresh_id.clone()))
                        .build(k)
                        .key(format!("process-refresh-{}", process.id))
                        .w(60.0),
                )
                .child(
                    Button::new("Copy logs").control_size(ControlSize::Small)
                        .variant(ButtonVariant::Ghost)
                        .on_press_tx(move |s: &mut State, tx| copy_process_logs(s, tx, copy_id.clone()))
                        .build(k)
                        .key(format!("process-copy-{}", process.id))
                        .w(72.0),
                ),
        );
    }
    card
}

fn processes_panel(s: &State, k: &Kit) -> El {
    let running = s.processes.iter().filter(|p| p.status == "running").count();
    let mut list = col().key("process-list").w_full().min_w(0.0).grow(1.0).min_h(0.0).gap(8.0).scroll(ScrollSpec::default());
    if s.processes.is_empty() {
        list = list.child(
            text("No background processes. Start one below or ask Maxx to use process_start.")
                .font(k.ty.small).color(soft(k)).w_full().min_w(0.0).wrap(),
        );
    }
    for process in &s.processes {
        let expanded = s.expanded_processes.contains(&process.id);
        list = list.child(process_card(process, expanded, k));
    }

    col()
        .key("processes-pane")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(k.c.page)
        .child(
            row().key("processes-header").w_full().h(sc(52.0, k)).px(14.0).gap(8.0).items_center()
                .child(text("PROCESSES").font(label(k)).color(dim(k)))
                .child(process_badge(format!("{}", s.processes.len()), soft(k), k.c.layer_01, k.c.border_base, k))
                .child(if running > 0 { process_badge(format!("{running} running"), success(k), k.c.success.bg, success(k), k) } else { el_none() })
                .child(row().grow(1.0))
                .child(
                    Button::new("Refresh").control_size(ControlSize::Small)
                        .variant(ButtonVariant::Outline)
                        .on_press(refresh_processes)
                        .build(k)
                        .key("process-refresh")
                        .w(66.0),
                )
                .child(
                    Button::new("Close").control_size(ControlSize::Small)
                        .variant(ButtonVariant::Ghost)
                        .on_press(|s: &mut State| s.show_processes = false)
                        .build(k)
                        .key("process-close")
                        .w(54.0),
                ),
        )
        .child(list.padding(10.0))
        .child(
            col().key("process-start-wrap").w_full().min_w(0.0).gap(6.0).padding(10.0)
                .border(1.0, k.c.border_base)
                .child(
                    row().key("process-start").w_full().min_w(0.0).gap(6.0).items_center()
                        .child(
                            TextInput::new(&s.process_command_edit)
                                .label("Background command")
                                .placeholder("bun run dev -- --port 5173")
                                .on_edit(|s: &mut State| &mut s.process_command_edit)
                                .on_submit(|s, _tx| start_process(s))
                                .build(k)
                                .key("process-command")
                                .grow(1.0)
                                .min_w(0.0)
                                .shrink(),
                        )
                        .child(
                            Button::new("Start").control_size(ControlSize::Small)
                                .variant(ButtonVariant::Contrast)
                                .on_press(start_process)
                                .build(k)
                                .key("process-start-button")
                                .w(56.0),
                        ),
                )
                .child(text("Public binds like 0.0.0.0 still require a gate when started by the model.").font(k.ty.text_xsmall).color(dim(k)).w_full().min_w(0.0).wrap()),
        )
}

/// Always-on, explicit turn state. A timeout must never leave the user guessing whether
/// the turn is still running, retrying, waiting, or stopped — and what to do next.
fn turn_banner(s: &State, k: &Kit) -> El {
    let tone = match s.phase {
        TurnPhase::Failed => danger(k),
        TurnPhase::Idle => success(k),
        _ => accent(k),
    };

    let headline = row().w_full().min_w(0.0).gap(9.0).items_center()
        .child(el().w(3.0).h(14.0).radius(2.0).fill(tone))
        .child(text(s.phase.label()).font(label(k)).color(tone))
        .child(
            text(s.status.clone()).font(k.ty.small_medium).color(ink(k))
                .w_full().min_w(0.0).shrink().wrap().max_lines(2).selectable(true),
        )
        .child(if s.can_retry {
            Button::new("Retry turn").control_size(ControlSize::Small)
                .variant(ButtonVariant::Contrast)
                .on_press(retry_turn)
                .build(k)
                .key("retry-turn")
                .w(84.0)
        } else {
            el_none()
        });

    let mut card = col().key("turn-banner").w_full().min_w(0.0).max_w(900.0)
        .padding(9.0)
        .gap(5.0)
        .radius(8.0)
        .fill(k.c.layer_03)
        .border(1.0, tone)
        .child(headline);

    if s.can_retry {
        card = card.child(
            text("Replay sends the same request again — tool actions that already completed may run twice.")
                .font(k.ty.small).color(soft(k))
                .w_full().min_w(0.0).wrap().selectable(true),
        );
    }

    row().key("turn-dock").w_full().min_w(0.0).justify_center().px(20.0).pb(6.0)
        .child(card)
}

fn composer(s: &State, k: &Kit) -> El {
    row()
        .key("composer-dock")
        .w_full()
        .min_w(0.0)
        .px(20.0)
        .pt(8.0)
        .pb(14.0)
        .justify_center()
        .child(
            col().key("composer-box").w_full().min_w(0.0).max_w(900.0).padding(11.0).gap(8.0)
                .radius(10.0)
                .fill(if s.busy { k.c.layer_03 } else { k.c.layer_02 })
                .border(1.0, if s.busy { accent(k) } else { k.c.border_strong })
                .child(
                    el().w(30.0).h(3.0).radius(2.0).fill(accent(k)),
                )
                .child(
                    TextArea::new(&s.draft)
                        .label("MESSAGE MAXX")
                        .placeholder("Tell runemaxx what to build…")
                        .plain()
                        .width(None)
                        .auto_grow(1, 5)
                        .on_edit(|s: &mut State| &mut s.draft)
                        .on_submit(send_prompt)
                        .build(k)
                        .key("composer")
                        .min_w(0.0)
                        .shrink(),
                )
                .child(
                    row().w_full().min_w(0.0).items_center().justify_between()
                        .child(text(if s.busy { "ENTER TO STEER · SHIFT+ENTER FOR NEWLINE" } else { "ENTER TO SEND · SHIFT+ENTER FOR NEWLINE" }).font(label(k)).color(dim(k)))
                        .child(
                            if s.busy {
                                row().gap(8.0).items_center()
                                    .child(ui_chip(s, k))
                                    .child(
                                        Button::new("Stop").variant(ButtonVariant::Danger).control_size(ControlSize::Small)
                                            .on_press(|s: &mut State| crate::state::stop(s))
                                            .build(k).key("stop").w(64.0),
                                    )
                                    .child(
                                        Button::new("Steer").variant(ButtonVariant::Submit).control_size(ControlSize::Small)
                                            .on_press_tx(send_prompt)
                                            .build(k).key("send").w(64.0),
                                    )
                            } else {
                                row().gap(8.0).items_center()
                                    .child(ui_chip(s, k))
                                    .child(
                                        Button::new("Send").variant(ButtonVariant::Submit).control_size(ControlSize::Small)
                                            .on_press_tx(send_prompt)
                                            .build(k).key("send").w(64.0),
                                    )
                            }
                        ),
                ),
        )
}

fn diff_pane(s: &State, k: &Kit) -> El {
    let path = s.diff.as_ref().map(|d| d.path.clone()).unwrap_or_default();
    col()
        .key("diff-pane")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(k.c.page)
        .child(
            row().key("diff-header").w_full().h(52.0).px(14.0).gap(10.0).items_center()
                .child(text("DIFF INSPECTOR").font(label(k)).color(dim(k)))
                .child(text(path).font(k.ty.small_medium).color(ink(k)).truncate_middle().shrink())
                .child(row().grow(1.0))
                .child(
                    Button::new("Close").control_size(ControlSize::Small).variant(ButtonVariant::Outline)
                        .on_press(close_diff).build(k).key("close-diff").w(58.0),
                ),
        )
        .child(
            DiffView::new(
                |s: &State| &s.diff.as_ref().expect("diff panel requires a diff").state,
                |s: &mut State| &mut s.diff.as_mut().expect("diff panel requires a diff").state,
            )
            .code_font(TextStyle { size: 13.5, line_height: 21.0, ..k.ty.mono })
            .build(s, k),
        )
}
