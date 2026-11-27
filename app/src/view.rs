use rune::{col, row, text, Cx, El, ScrollSpec};
use rune_kit::diff::DiffView;
use rune_kit::markdown::Markdown;
use rune_kit::shell::{RowStatus, Sidebar, SidebarRow, SplitView, Toolbar};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, TextArea};
use serde_json::Value;

use crate::state::{
    answer_approval, clear_diagnostics, close_diff, delete_session, diagnostics_text, new_session,
    save_api_key, select_session, send_prompt, set_model, set_provider, stop, tool_label,
    toggle_auto_approve, ChatMessage, Role, State,
};

fn danger_color() -> rune::Color {
    rune::oklch(0.68, 0.16, 25.0)
}

fn success_color() -> rune::Color {
    rune::oklch(0.72, 0.13, 150.0)
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = rune_theme_opencode::kit(cx.system_dark());
    let c = &k.c;

    let main = col()
        .key("main")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(c.bg_base)
        .child(header(s, k))
        .child(if s.show_settings { settings(s, k) } else { el_none() })
        .child(transcript(s, k).grow(1.0))
        .child(approvals(s, k))
        .child(diagnostics(s, k))
        .child(composer(s, k));

    let toolbar = Toolbar::new()
        .title("qflow · Rune Coder")
        .trailing(
            row()
                .gap(8.0)
                .items_center()
                .child(text(status_text(s)).font(k.ty.small).color(c.text_muted))
                .child(
                    Button::new("Settings")
                        .control_size(ControlSize::Small)
                        .variant(if s.show_settings { ButtonVariant::Contrast } else { ButtonVariant::Ghost })
                        .on_press(|s: &mut State| s.show_settings = !s.show_settings)
                        .build(k)
                        .key("settings-toggle"),
                ),
        );

    let mut split = SplitView::new(main)
        .sidebar(&s.sidebar, |s: &mut State| &mut s.sidebar, sidebar(s, k))
        .toolbar(toolbar)
        .titlebar_inset(cx.titlebar_inset())
        .frame_inset(8.0)
        .toolbar_in_panel();

    if s.diff.is_some() {
        split = split.inspector(&s.inspector, |s: &mut State| &mut s.inspector, diff_pane(s, k));
    }
    split.build(k)
}

fn el_none() -> El {
    col().h(0.0)
}

fn status_text(s: &State) -> String {
    if s.provider.is_empty() {
        s.status.clone()
    } else {
        format!("{} · {} · {}", s.status, s.provider, s.model)
    }
}

fn sidebar(s: &State, k: &Kit) -> El {
    let mut list = Sidebar::new().label("Sessions");
    for session in &s.sessions {
        let id = session.id.clone();
        let close_id = id.clone();
        let selected = s.selected == session.id;
        let mut entry = SidebarRow::new(session.title.clone())
            .subtitle(if session.running { "running".into() } else { session.preview.clone() })
            .selected(selected)
            .on_select(move |s: &mut State, _| select_session(s, id.clone()))
            .on_close(move |s: &mut State, _| delete_session(s, close_id.clone()));
        if session.running {
            entry = entry.status(RowStatus::Attention);
        }
        list = list.child(entry.build(k).key(format!("session-{}", session.id)));
    }
    list.child(
        Button::new("New session")
            .variant(ButtonVariant::Outline)
            .control_size(ControlSize::Small)
            .on_press(new_session)
            .build(k)
            .key("new-session"),
    )
    .build(k)
}

fn header(s: &State, k: &Kit) -> El {
    let c = &k.c;
    row()
        .key("header")
        .w_full()
        .h(38.0)
        .px(16.0)
        .gap(10.0)
        .items_center()
        .child(text("workspace").font(k.ty.small).color(c.text_faint))
        .child(text(s.cwd.clone()).font(k.ty.small_medium).color(c.text_base).truncate_middle())
        .child(row().grow(1.0))
        .child(
            text(if s.busy { "working" } else { "idle" })
                .font(k.ty.small)
                .color(if s.busy { k.c.text_accent } else { c.text_muted }),
        )
}

fn settings(s: &State, k: &Kit) -> El {
    let c = &k.c;
    let mut providers = row().key("providers").w_full().gap(6.0).children(s.providers.iter().map(|p| {
        let provider = p.id.clone();
        Button::new(p.label.clone())
            .control_size(ControlSize::Small)
            .variant(if s.provider == p.id { ButtonVariant::Contrast } else { ButtonVariant::Ghost })
            .on_press(move |s: &mut State| set_provider(s, provider.clone()))
            .build(k)
            .key(format!("provider-{}", p.id))
    }));

    if let Some(current) = s.providers.iter().find(|p| p.id == s.provider) {
        let models = current.models.clone();
        let offset = models.iter().position(|m| m == &s.model).unwrap_or(0);
        let next = models.get((offset + 1) % models.len().max(1)).cloned().unwrap_or_default();
        providers = providers.child(
            Button::new(format!("Model: {}", if s.model.is_empty() { "—" } else { &s.model }))
                .control_size(ControlSize::Small)
                .variant(ButtonVariant::Outline)
                .on_press(move |s: &mut State| set_model(s, next.clone()))
                .build(k)
                .key("model-cycle"),
        );
    }

    col()
        .key("settings")
        .w_full()
        .padding(12.0)
        .gap(8.0)
        .fill(c.layer_01)
        .border(1.0, c.border_weak)
        .radius(k.radius.lg)
        .child(providers)
        .child(row().w_full().gap(8.0).items_center().child(
            TextArea::new(&s.api_key_edit)
                .label("API key")
                .placeholder(if s.has_key { "Key stored · paste to replace" } else { "Paste API key" })
                .secure()
                .plain()
                .width(None)
                .rows(1)
                .on_edit(|s: &mut State| &mut s.api_key_edit)
                .build(k)
                .key("api-key"),
        ).child(
            Button::new("Save key")
                .control_size(ControlSize::Small)
                .on_press(save_api_key)
                .build(k)
                .key("save-key"),
        ))
        .child(row().w_full().gap(8.0).items_center()
            .child(text("Auto-approve tools").font(k.ty.small).color(c.text_muted))
            .child(
                Button::new(if s.auto_approve { "On" } else { "Off" })
                    .control_size(ControlSize::Small)
                    .variant(if s.auto_approve { ButtonVariant::Contrast } else { ButtonVariant::Neutral })
                    .on_press(toggle_auto_approve)
                    .build(k)
                    .key("auto-approve"),
            ))
}

fn transcript(s: &State, k: &Kit) -> El {
    let c = &k.c;
    let mut list = col()
        .key("transcript")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(16.0)
        .gap(14.0)
        .scroll(ScrollSpec::stick_bottom());

    if s.messages.is_empty() {
        list = list.child(
            col().key("empty").w_full().padding(24.0).gap(8.0).center()
                .child(text("Ask qflow to inspect, edit, or test your code.").font(k.ty.body).color(c.text_muted))
                .child(text("Tools are approved one by one unless you turn on auto-approve.").font(k.ty.small).color(c.text_faint)),
        );
    }
    for (index, message) in s.messages.iter().enumerate() {
        list = list.child(message_view(message, index, k));
    }
    list
}

fn message_view(message: &ChatMessage, index: usize, k: &Kit) -> El {
    let c = &k.c;
    let key = format!("msg-{index}");
    match message.role {
        Role::User => col()
            .key(key)
            .w_full()
            .gap(4.0)
            .padding(12.0)
            .fill(c.layer_02)
            .radius(k.radius.md)
            .child(text("You").font(k.ty.small_medium).color(c.text_muted))
            .child(text(message.text.clone()).font(k.ty.body).color(c.text_base).wrap()),
        Role::Assistant => row()
            .key(key)
            .w_full()
            .gap(10.0)
            .child(
                col().size(24.0, 24.0).radius(7.0).center().fill(rune::tok::accent(0, true))
                    .child(text("Q").font(k.ty.small_medium).color(rune::Color::WHITE)),
            )
            .child(
                col().grow(1.0).gap(4.0)
                    .child(text("qflow").font(k.ty.small_medium).color(c.text_muted))
                    .child(Markdown::new(message.text.clone()).streaming(message.streaming).build(k))
                    .child(if message.streaming {
                        text("▍").font(k.ty.body).color(c.text_accent)
                    } else {
                        el_none()
                    }),
            ),
        Role::Tool => {
            let mut card = col()
                .key(key)
                .w_full()
                .gap(6.0)
                .padding(10.0)
                .fill(c.layer_01)
                .border(1.0, c.border_weak)
                .radius(k.radius.md)
                .child(row().w_full().gap(8.0).items_center()
                    .child(text("tool").font(k.ty.small).color(c.text_faint))
                    .child(text(tool_label(&message.name)).font(k.ty.small_medium).color(c.text_base))
                    .child(if message.error.is_some() {
                        text("failed").font(k.ty.small).color(danger_color())
                    } else {
                        text("ok").font(k.ty.small).color(success_color())
                    }));
            if message.args != Value::Null {
                card = card.child(text(compact_json(&message.args)).font(k.ty.mono).color(c.text_muted).wrap());
            }
            if let Some(error) = &message.error {
                card = card.child(text(error.clone()).font(k.ty.small).color(danger_color()).wrap());
            } else if let Some(result) = &message.result {
                card = card.child(text(compact_json(result)).font(k.ty.small).color(c.text_faint).wrap().max_lines(4));
            }
            if let Some(diff) = message.diff.clone() {
                card = card.child(
                    Button::new(format!("View diff · {}", diff.path))
                        .control_size(ControlSize::Small)
                        .variant(ButtonVariant::Outline)
                        .on_press(move |s: &mut State| {
                            crate::state::open_diff(s, &diff);
                        })
                        .build(k)
                        .key(format!("diff-{index}")),
                );
            }
            card
        }
    }
}

fn compact_json(value: &Value) -> String {
    let text = serde_json::to_string(value).unwrap_or_default();
    if text.len() > 360 { format!("{}…", &text[..360]) } else { text }
}

fn approvals(s: &State, k: &Kit) -> El {
    let c = &k.c;
    let mut list = col().key("approvals").w_full().gap(8.0);
    for (index, approval) in s.approvals.iter().enumerate() {
        let approve_index = index;
        let deny_index = index;
        list = list.child(
            col().key(format!("approval-{index}")).w_full().gap(8.0).padding(12.0)
                .fill(c.layer_02).border(1.0, c.border_base).radius(k.radius.md)
                .child(row().w_full().gap(8.0).items_center()
                    .child(text("Approval required").font(k.ty.ui_medium).color(c.text_base))
                    .child(text(tool_label(&approval.tool)).font(k.ty.mono).color(c.text_accent)))
                .child(text(approval.reason.clone()).font(k.ty.small).color(c.text_base).wrap())
                .child(text(approval.preview.clone()).font(k.ty.mono).color(c.text_muted).wrap())
                .child(row().w_full().gap(8.0)
                    .child(Button::new("Approve").variant(ButtonVariant::Contrast).control_size(ControlSize::Small)
                        .on_press(move |s: &mut State| answer_approval(s, approve_index, true, false)).build(k).key("approve"))
                    .child(Button::new("Always").control_size(ControlSize::Small)
                        .on_press(move |s: &mut State| answer_approval(s, approve_index, true, true)).build(k).key("approve-always"))
                    .child(Button::new("Deny").variant(ButtonVariant::Danger).control_size(ControlSize::Small)
                        .on_press(move |s: &mut State| answer_approval(s, deny_index, false, false)).build(k).key("deny"))),
        );
    }
    list
}

fn diagnostics(s: &State, k: &Kit) -> El {
    if s.diagnostics.is_empty() {
        return el_none();
    }
    let c = &k.c;
    col()
        .key("diagnostics")
        .w_full()
        .h(132.0)
        .gap(6.0)
        .padding(10.0)
        .fill(c.layer_02)
        .border(1.0, c.border_base)
        .radius(k.radius.md)
        .child(
            row().key("diagnostics-header").w_full().gap(8.0).items_center()
                .child(text("Diagnostics").font(k.ty.small_medium).color(c.text_base))
                .child(row().grow(1.0))
                .child(
                    Button::new("Copy all")
                        .control_size(ControlSize::Small)
                        .on_press_tx(|s: &mut State, tx| {
                            tx.copy(diagnostics_text(s));
                            s.status = "Diagnostics copied".into();
                        })
                        .build(k)
                        .key("copy-diagnostics"),
                )
                .child(
                    Button::new("Clear")
                        .control_size(ControlSize::Small)
                        .variant(ButtonVariant::Ghost)
                        .on_press(clear_diagnostics)
                        .build(k)
                        .key("clear-diagnostics"),
                ),
        )
        .child(
            col().key("diagnostics-log").w_full().h(86.0).min_h(0.0).scroll(ScrollSpec::stick_bottom())
                .child(text(diagnostics_text(s)).font(k.ty.mono).color(c.text_muted).wrap().selectable(true)),
        )
}

fn composer(s: &State, k: &Kit) -> El {
    let c = &k.c;
    col()
        .key("composer-box")
        .w_full()
        .padding(10.0)
        .gap(8.0)
        .fill(c.layer_01)
        .border(1.0, c.border_base)
        .radius(k.radius.lg)
        .child(
            TextArea::new(&s.draft)
                .label("Message")
                .placeholder("Ask qflow to inspect, edit, or run tests…")
                .plain()
                .width(None)
                .auto_grow(1, 5)
                .on_edit(|s: &mut State| &mut s.draft)
                .on_submit(send_prompt)
                .build(k)
                .key("composer"),
        )
        .child(row().w_full().items_center().justify_between()
            .child(text("Enter to send · Shift+Enter for newline").font(k.ty.small).color(c.text_faint))
            .child(
                Button::new(if s.busy { "Stop" } else { "Send" })
                    .variant(if s.busy { ButtonVariant::Danger } else { ButtonVariant::Submit })
                    .control_size(ControlSize::Small)
                    .on_press_tx(|s: &mut State, tx| {
                        if s.busy { stop(s); } else { send_prompt(s, tx); }
                    })
                    .build(k)
                    .key("send"),
            ))
}

fn diff_pane(s: &State, k: &Kit) -> El {
    let c = &k.c;
    let path = s.diff.as_ref().map(|d| d.path.clone()).unwrap_or_default();
    col()
        .key("diff-pane")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(c.bg_base)
        .child(row().key("diff-header").w_full().h(44.0).px(12.0).gap(8.0).items_center()
            .child(text(path).font(k.ty.ui_medium).color(c.text_base).truncate_middle())
            .child(row().grow(1.0))
            .child(Button::new("Close").control_size(ControlSize::Small).variant(ButtonVariant::Ghost)
                .on_press(close_diff).build(k).key("close-diff")))
        .child(
            DiffView::new(
                |s: &State| &s.diff.as_ref().expect("diff panel requires a diff").state,
                |s: &mut State| &mut s.diff.as_mut().expect("diff panel requires a diff").state,
            )
            .build(s, k)
        )
}
