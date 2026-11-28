use rune::{
    col, color::hex, el, row, text, Color, Cx, El, ScrollSpec, SurfaceFit, TextStyle,
};
use rune_kit::diff::DiffView;
use rune_kit::markdown::{Markdown, MarkdownStyle};
use rune_kit::shell::{SidebarToggle, SplitView, Toolbar};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, PaletteSeed, TextArea, TextInput};
use serde_json::Value;

use crate::state::{
    answer_approval, cancel_delete_project, clear_diagnostics, close_diff, confirm_delete_project,
    create_project, cycle_approval_mode, delete_session, diagnostics_text, new_session,
    request_delete_project, request_project_export, retry_turn, save_api_key, save_maxx_home,
    select_project, select_session, send_prompt, set_approval_mode, set_model, set_provider, stop,
    tool_label, toggle_auto_approve, toggle_theme, ApprovalMode, ChatMessage, Role, SessionMeta,
    State, TurnPhase,
};

fn label(_k: &Kit) -> TextStyle {
    TextStyle::new(10.0, 700.0).tracking(1.2)
}

fn title(_k: &Kit) -> TextStyle {
    TextStyle::new(18.0, 650.0).tracking(-0.2)
}

/// Two flat, opaque themes. The derived palette supplies surfaces and controls; the text
/// ramp is overridden so even small labels clear 4.5:1 against every surface we paint.
fn kit(dark: bool) -> Kit {
    let (bg, fg, accent, muted, faint) = if dark {
        (
            hex("#0B0D10").expect("dark bg"),
            hex("#FFFFFF").expect("dark fg"),
            hex("#8EC5FF").expect("dark accent"),
            hex("#D6DAE0").expect("dark muted"),
            hex("#B8BEC7").expect("dark faint"),
        )
    } else {
        (
            hex("#FFFFFF").expect("light bg"),
            hex("#101317").expect("light fg"),
            hex("#005FCC").expect("light accent"),
            hex("#3C4148").expect("light muted"),
            hex("#4B5159").expect("light faint"),
        )
    };
    let mut k = Kit::from_palette(PaletteSeed { bg, fg, accent });
    k.c.text_muted = muted;
    k.c.text_faint = faint;
    k
}

fn ink(k: &Kit) -> Color { k.c.text_base }
fn soft(k: &Kit) -> Color { k.c.text_muted }
fn dim(k: &Kit) -> Color { k.c.text_faint }
fn accent(k: &Kit) -> Color { k.c.text_accent }
fn danger(k: &Kit) -> Color { k.c.danger.fg }
fn success(k: &Kit) -> Color { k.c.success.fg }

fn markdown_style(k: &Kit) -> MarkdownStyle {
    MarkdownStyle::from_kit(k)
        .inline_code_text(accent(k))
        .body_font(TextStyle { size: 15.0, line_height: 23.0, ..k.ty.body })
        .code_block_font(TextStyle { size: 13.0, line_height: 20.0, ..k.ty.mono })
}

fn el_none() -> El { col().h(0.0) }

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = kit(s.dark);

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
        .child(permission_bar(s, &k))
        .child(if s.show_settings { settings(s, &k) } else { el_none() })
        .child(transcript(s, &k).grow(1.0))
        .child(approvals(s, &k))
        .child(diagnostics(s, &k))
        .child(turn_banner(s, &k))
        .child(composer(s, &k));

    let toolbar = Toolbar::new()
        .trailing(
            row().gap(8.0).items_center()
                .child(status_pill(s, &k))
                .child(
                    Button::new(if s.dark { "Dark" } else { "Light" })
                        .control_size(ControlSize::Small)
                        .variant(ButtonVariant::Outline)
                        .on_press(toggle_theme)
                        .build(&k)
                        .key("theme-toggle")
                        .w(64.0),
                )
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

    if s.diff.is_some() {
        split = split.inspector(&s.inspector, |s: &mut State| &mut s.inspector, diff_pane(s, &k));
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
        .gap(8.0)
        .items_center()
        .child(brand_mark(s, k, 28.0))
        .child(
            col().gap(0.0)
                .child(text("Maxx").font(TextStyle::new(15.0, 700.0).tracking(-0.3)).color(ink(k)))
                .child(text("AGENTIC STUDIO").font(label(k)).color(dim(k))),
        )
}

/// The title bar's leading brand. It follows the sidebar toggle instead of duplicating the logo
/// in the toolbar: full wordmark while the sidebar is open, icon-only when it is hidden.
fn titlebar_brand(s: &State, k: &Kit, inset: f32) -> El {
    let brand = if s.sidebar.is_open() {
        brand(s, k).key("titlebar-brand").absolute(10.0, 9.0)
    } else {
        let toggle_left = if inset > 0.0 { inset + 8.0 } else { 12.0 };
        brand_mark(s, k, 26.0)
            .key("titlebar-mark")
            .absolute(toggle_left + 28.0, 15.0)
    };
    brand.window_drag().raise()
}

fn status_text(s: &State) -> String {
    if s.provider.is_empty() {
        s.status.clone()
    } else {
        format!("{} · {} · {}", s.status, s.provider, s.model)
    }
}

fn status_pill(s: &State, k: &Kit) -> El {
    let tone = match s.phase {
        TurnPhase::Failed => danger(k),
        TurnPhase::Idle => success(k),
        _ => accent(k),
    };
    row()
        .key("status-pill")
        .max_w(420.0)
        .padding(5.0)
        .px(10.0)
        .gap(8.0)
        .items_center()
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
        .radius(8.0)
        .child(el().size(7.0, 7.0).radius(4.0).fill(tone))
        .child(
            text(format!("{} · {}", s.phase.label(), status_text(s)))
                .font(k.ty.small).color(ink(k)).truncate_middle(),
        )
}

fn header(s: &State, k: &Kit) -> El {
    row()
        .key("header")
        .w_full()
        .h(44.0)
        .px(20.0)
        .gap(10.0)
        .items_center()
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
        .child(text("PROJECT").font(label(k)).color(dim(k)))
        .child(text(s.cwd.clone()).font(k.ty.mono).color(ink(k)).truncate_middle().shrink())
        .child(row().grow(1.0))
        .child(
            row().key("home-chip").padding(4.0).px(9.0).radius(7.0)
                .fill(k.c.layer_02)
                .border(1.0, k.c.border_base)
                .child(text(format!("MAXX · {}", s.projects.len())).font(k.ty.small).color(soft(k))),
        )
}

/// Always visible: the user should never have to open a panel to see or change permissions.
fn permission_bar(s: &State, k: &Kit) -> El {
    let mode = s.selected_mode();
    let waiting = s.approvals.len();
    let modes = row().key("approval-modes").gap(6.0).items_center().children([
        ApprovalMode::Ask,
        ApprovalMode::Auto,
        ApprovalMode::Locked,
    ].into_iter().map(|m| {
        Button::new(m.label())
            .control_size(ControlSize::Small)
            .variant(if mode == m { ButtonVariant::Contrast } else { ButtonVariant::Outline })
            .on_press(move |s: &mut State| set_approval_mode(s, m))
            .build(k)
            .key(format!("approval-mode-{}", m.label()))
            .w(58.0)
    }));

    row()
        .key("permissions")
        .w_full()
        .h(42.0)
        .px(20.0)
        .gap(10.0)
        .items_center()
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
        .child(text("PERMISSIONS").font(label(k)).color(dim(k)))
        .child(modes)
        .child(text(mode.detail()).font(k.ty.small).color(soft(k)).truncate_middle().shrink())
        .child(row().grow(1.0))
        .child(
            text(if waiting > 0 { format!("{waiting} waiting") } else { "No pending requests".into() })
                .font(k.ty.small_medium)
                .color(if waiting > 0 { danger(k) } else { soft(k) }),
        )
}

fn sidebar(s: &State, k: &Kit) -> El {
    let mut sessions = col()
        .key("session-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(6.0)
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
    let mode = session.approval_mode;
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
        .min_h(52.0)
        .min_w(0.0)
        .padding(10.0)
        .gap(9.0)
        .items_center()
        .fill(if selected { k.c.layer_03 } else { k.c.layer_02 })
        .border(1.0, if selected { accent(k) } else { k.c.border_base })
        .radius(8.0)
        .on_press(move |s: &mut State| select_session(s, id.clone()))
        .child(el().size(8.0, 8.0).radius(4.0).fill(dot))
        .child(
            col().grow(1.0).min_w(0.0).shrink().gap(3.0)
                .child(text(session.title.clone()).font(k.ty.small_medium).color(ink(k)).truncate_middle())
                .child(
                    text(if session.running { "running now".into() } else { session.preview.clone() })
                        .font(k.ty.small).color(soft(k)).truncate_middle(),
                ),
        )
        .child(text(mode.label()).font(label(k)).color(if mode == ApprovalMode::Locked { danger(k) } else { soft(k) }))
        .child(
            Button::new("×")
                .control_size(ControlSize::Small)
                .variant(ButtonVariant::Ghost)
                .on_press(move |s: &mut State| delete_session(s, close_id.clone()))
                .build(k)
                .key(format!("session-close-{}", session.id))
                .w(24.0),
        )
}

fn project_panel(s: &State, k: &Kit) -> El {
    const SHOWN: usize = 5;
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
        for project in s.projects.iter().take(SHOWN) {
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
                text("No folders yet — create one below to start a project.")
                    .font(k.ty.small).color(soft(k)).w_full().wrap().max_lines(2),
            );
        } else if s.projects.len() > SHOWN {
            list = list.child(
                text(format!("+ {} more in MAXX home", s.projects.len() - SHOWN))
                    .font(k.ty.small).color(dim(k)).w_full(),
            );
        }
        col()
            .key("project-body")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(7.0)
            .child(
                text("Select a project · ZIP to export · × to delete.")
                    .font(k.ty.small).color(dim(k)).w_full().min_w(0.0).wrap().max_lines(2),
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
        .border(1.0, k.c.border_base)
        .child(
            row().key("project-caption").w_full().items_center()
                .child(text("PROJECTS").font(label(k)).color(dim(k)))
                .child(row().grow(1.0))
                .child(text(format!("{:02}", s.projects.len())).font(k.ty.small).color(soft(k))),
        )
        .child(body)
}

fn settings(s: &State, k: &Kit) -> El {
    let mut providers = row().key("providers").gap(6.0).items_center().flex_wrap()
        .children(s.providers.iter().map(|p| {
            let provider = p.id.clone();
            Button::new(p.label.clone())
                .control_size(ControlSize::Small)
                .variant(if s.provider == p.id { ButtonVariant::Contrast } else { ButtonVariant::Outline })
                .on_press(move |s: &mut State| set_provider(s, provider.clone()))
                .build(k)
                .key(format!("provider-{}-panel", p.id))
        }));

    if let Some(current) = s.providers.iter().find(|p| p.id == s.provider) {
        let models = current.models.clone();
        let offset = models.iter().position(|m| m == &s.model).unwrap_or(0);
        let next = models.get((offset + 1) % models.len().max(1)).cloned().unwrap_or_default();
        providers = providers.child(
            Button::new(format!("Model · {}", if s.model.is_empty() { "—" } else { &s.model }))
                .control_size(ControlSize::Small)
                .variant(ButtonVariant::Outline)
                .on_press(move |s: &mut State| set_model(s, next.clone()))
                .build(k)
                .key("model-cycle"),
        );
    }

    let key_ready = s.has_key || s.providers.iter()
        .find(|p| p.id == s.provider)
        .map_or(false, |p| !p.needs_key);

    col()
        .key("controls")
        .w_full()
        .min_w(0.0)
        .padding(12.0)
        .gap(9.0)
        .radius(10.0)
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_base)
        .child(
            row().w_full().min_w(0.0).items_center().gap(8.0)
                .child(text("MODEL").font(label(k)).color(dim(k)))
                .child(providers.grow(1.0).min_w(0.0).shrink())
                .child(
                    row().padding(4.0).px(8.0).radius(6.0)
                        .fill(if key_ready { k.c.success.bg } else { k.c.danger.bg })
                        .border(1.0, if key_ready { success(k) } else { danger(k) })
                        .child(
                            text(if key_ready { "KEY READY" } else { "KEY NEEDED" })
                                .font(label(k))
                                .color(if key_ready { success(k) } else { danger(k) }),
                        ),
                ),
        )
        .child(
            row().w_full().min_w(0.0).gap(8.0).items_center()
                .child(
                    TextArea::new(&s.api_key_edit)
                        .label("API key")
                        .placeholder(if s.has_key { "Stored · paste to replace" } else { "Paste API key" })
                        .secure()
                        .plain()
                        .width(None)
                        .rows(1)
                        .on_edit(|s: &mut State| &mut s.api_key_edit)
                        .build(k)
                        .key("api-key")
                        .grow(1.0)
                        .min_w(0.0)
                        .shrink(),
                )
                .child(
                    Button::new("Save key").control_size(ControlSize::Small)
                        .on_press(save_api_key).build(k).key("save-key").w(72.0),
                ),
        )
        .child(
            row().w_full().min_w(0.0).gap(8.0).items_center()
                .child(text("MAXX HOME").font(label(k)).color(dim(k)))
                .child(
                    TextArea::new(&s.maxx_home_edit)
                        .label("Projects folder")
                        .placeholder(&s.maxx_home)
                        .plain()
                        .width(None)
                        .rows(1)
                        .on_edit(|s: &mut State| &mut s.maxx_home_edit)
                        .build(k)
                        .key("maxx-home")
                        .grow(1.0)
                        .min_w(0.0)
                        .shrink(),
                )
                .child(
                    Button::new("Set folder").control_size(ControlSize::Small)
                        .on_press(save_maxx_home).build(k).key("set-home").w(78.0),
                ),
        )
        .child(
            row().w_full().min_w(0.0).gap(10.0).items_center()
                .child(text("DEFAULT").font(label(k)).color(dim(k)))
                .child(cycle_approval_mode_button(s, k))
                .child(
                    text(format!("New sessions start in {} mode.", if s.auto_approve { "Auto" } else { "Ask" }))
                        .font(k.ty.small).color(soft(k)).truncate_middle().shrink(),
                )
                .child(row().grow(1.0))
                .child(
                    Button::new(if s.auto_approve { "Default · Auto" } else { "Default · Ask" })
                        .control_size(ControlSize::Small)
                        .variant(ButtonVariant::Outline)
                        .on_press(toggle_auto_approve)
                        .build(k)
                        .key("default-approval"),
                ),
        )
}

fn cycle_approval_mode_button(s: &State, k: &Kit) -> El {
    Button::new(format!("Cycle · {}", s.selected_mode().label()))
        .control_size(ControlSize::Small)
        .variant(ButtonVariant::Outline)
        .on_press(cycle_approval_mode)
        .build(k)
        .key("approval-mode-cycle")
        .w(92.0)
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
        inner = inner.child(
            col().key("empty").w_full().min_w(0.0).padding(36.0).gap(10.0)
                .child(if let Some(logo) = &s.logo {
                    el().size(64.0, 64.0).radius(12.0).pixels_fit(logo.pixels(), SurfaceFit::Fit)
                } else {
                    el().size(64.0, 64.0).radius(12.0).fill(k.c.bg_contrast).center()
                        .child(text("M").font(title(k)).color(k.c.text_contrast))
                })
                .child(text("Maxx is ready.").font(title(k)).color(ink(k)))
                .child(text("Tell runemaxx what to inspect, build, or verify.").font(k.ty.body).color(soft(k))),
        );
    }
    for (index, message) in s.messages.iter().enumerate() {
        inner = inner.child(message_view(message, index, k));
    }

    col()
        .key("transcript")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::stick_bottom())
        .child(row().key("transcript-column").w_full().justify_center().child(inner))
}

fn message_view(message: &ChatMessage, index: usize, k: &Kit) -> El {
    let key = format!("msg-{index}");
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
        Role::Assistant => row()
            .key(key)
            .w_full()
            .min_w(0.0)
            .gap(11.0)
            .child(
                el().size(26.0, 26.0).radius(7.0).fill(k.c.bg_contrast).center()
                    .child(text("R").font(k.ty.small_medium).color(k.c.text_contrast)),
            )
            .child(
                col().grow(1.0).min_w(0.0).shrink().gap(4.0)
                    .child(text("MAXX").font(label(k)).color(dim(k)))
                    .child(Markdown::new(message.text.clone()).streaming(message.streaming).style(markdown_style(k)).build(k))
                    .child(if message.streaming { text("▍").font(k.ty.body).color(accent(k)) } else { el_none() }),
            ),
        Role::Tool => {
            let failed = message.error.is_some();
            let tone = if failed { danger(k) } else { success(k) };
            let mut card = col()
                .key(key)
                .w_full()
                .min_w(0.0)
                .gap(6.0)
                .padding(11.0)
                .radius(8.0)
                .fill(k.c.layer_02)
                .border(1.0, k.c.border_base)
                .child(
                    row().w_full().min_w(0.0).gap(8.0).items_center()
                        .child(el().size(6.0, 6.0).radius(3.0).fill(tone))
                        .child(text("TOOL").font(label(k)).color(dim(k)))
                        .child(text(tool_label(&message.name)).font(k.ty.small_medium).color(ink(k)).truncate_middle().shrink())
                        .child(row().grow(1.0))
                        .child(text(if failed { "FAILED" } else { "OK" }).font(label(k)).color(tone)),
                )
                .child(
                    text(tool_args_label(&message.name, &message.args))
                        .font(k.ty.small_medium).color(ink(k))
                        .wrap().max_lines(2).min_w(0.0).shrink().selectable(true),
                );

            if let Some(error) = &message.error {
                card = card.child(
                    text(error.clone()).font(k.ty.small).color(tone)
                        .wrap().max_lines(3).min_w(0.0).shrink().selectable(true),
                );
            } else {
                card = card.child(
                    text(tool_result_label(&message.name, message.result.as_ref()))
                        .font(k.ty.small).color(soft(k))
                        .wrap().max_lines(3).min_w(0.0).shrink().selectable(true),
                );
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

fn field(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or("").to_owned()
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
    if s.diagnostics.is_empty() {
        return el_none();
    }
    let latest = s.diagnostics.last().cloned().unwrap_or_default();
    row().key("diagnostics-dock").w_full().min_w(0.0).justify_center().px(20.0).pb(8.0).child(
        col().key("diagnostics").w_full().min_w(0.0).max_w(760.0)
            .padding(10.0).gap(6.0)
            .radius(8.0)
            .fill(k.c.layer_03)
            .border(1.0, danger(k))
            .child(
                row().key("diagnostics-header").w_full().min_w(0.0).gap(8.0).items_center()
                    .child(text("DIAGNOSTICS").font(label(k)).color(danger(k)))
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
                    ),
            )
            .child(
                text(latest).font(k.ty.small).color(ink(k))
                    .w_full().min_w(0.0).truncate_middle().selectable(true),
            ),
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
                .fill(k.c.layer_02)
                .border(1.0, k.c.border_base)
                .child(
                    TextArea::new(&s.draft)
                        .label("Message")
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
                        .child(text("ENTER TO SEND · SHIFT+ENTER FOR NEWLINE").font(label(k)).color(dim(k)))
                        .child(
                            Button::new(if s.busy { "Stop" } else { "Send" })
                                .variant(if s.busy { ButtonVariant::Danger } else { ButtonVariant::Submit })
                                .control_size(ControlSize::Small)
                                .on_press_tx(|s: &mut State, tx| {
                                    if s.busy { stop(s); } else { send_prompt(s, tx); }
                                })
                                .build(k)
                                .key("send")
                                .w(64.0),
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
