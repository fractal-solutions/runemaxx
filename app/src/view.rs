use std::f32::consts::PI;

use rune::{col, el, row, text, Color, Cx, El, Shadow, TextStyle, Transition};
use rune::{oklcha, ScrollSpec, SystemMaterial};
use rune_kit::diff::DiffView;
use rune_kit::markdown::Markdown;
use rune_kit::shell::{SplitView, Toolbar};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, TextArea};
use serde_json::Value;

use crate::state::{
    answer_approval, clear_diagnostics, close_diff, delete_session, diagnostics_text, new_session,
    save_api_key, select_session, send_prompt, set_model, set_provider, stop, tool_label,
    toggle_auto_approve, ChatMessage, Role, SessionMeta, State,
};

fn micro(_k: &Kit) -> TextStyle {
    TextStyle::new(10.0, 620.0).tracking(1.25)
}

fn display(_k: &Kit) -> TextStyle {
    TextStyle::new(21.0, 620.0).tracking(-0.35)
}

fn neon(k: &Kit, hue: f32) -> Color {
    oklcha(0.72, 0.16, hue, k.alpha(k.c.text_accent, 1.0).a)
}

fn glow(_k: &Kit, x: f32, y: f32, size: f32, hue: f32, alpha: f32) -> El {
    let color = oklcha(0.72, 0.17, hue, alpha);
    el()
        .key(format!("glow-{hue}-{x}"))
        .absolute(x, y)
        .size(size, size)
        .radius(size * 0.5)
        .radial_gradient(
            [0.5, 0.5],
            size * 0.5,
            &[
                (0.0, color),
                (0.38, color.alpha(0.42)),
                (1.0, Color::TRANSPARENT),
            ],
        )
        .layer_opacity(0.85)
}

fn ambient(k: &Kit) -> El {
    let c = &k.c;
    el()
        .key("ambient")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(c.bg_base)
        .linear_gradient(
            PI,
            &[
                (0.0, oklcha(0.115, 0.026, 265.0, 1.0)),
                (0.5, oklcha(0.095, 0.042, 300.0, 1.0)),
                (1.0, oklcha(0.075, 0.024, 225.0, 1.0)),
            ],
        )
        .child(glow(k, -170.0, -130.0, 520.0, 305.0, 0.34))
        .child(glow(k, 740.0, 90.0, 460.0, 245.0, 0.24))
        .child(glow(k, 180.0, 520.0, 640.0, 285.0, 0.16))
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let k = rune_theme_opencode::kit(cx.system_dark());

    let main = col()
        .key("main")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(ambient(k))
        .child(header(s, k))
        .child(if s.show_settings { settings(s, k) } else { el_none() })
        .child(transcript(s, k).grow(1.0))
        .child(approvals(s, k))
        .child(diagnostics(s, k))
        .child(composer(s, k));

    let toolbar = Toolbar::new()
        .leading(brand(k))
        .trailing(
            row().gap(12.0).items_center()
                .child(status_pill(s, k))
                .child(
                    Button::new("Settings")
                        .control_size(ControlSize::Small)
                        .variant(if s.show_settings { ButtonVariant::Contrast } else { ButtonVariant::Ghost })
                        .on_press(|s: &mut State| s.show_settings = !s.show_settings)
                        .build(k)
                        .key("settings-toggle"),
                ),
        )
        .material(SystemMaterial::Glass);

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

fn brand(k: &Kit) -> El {
    let c = &k.c;
    row()
        .key("brand")
        .gap(10.0)
        .items_center()
        .child(
            el().key("brand-mark").size(32.0, 32.0).radius(11.0).continuous_corners()
                .linear_gradient(
                    PI,
                    &[
                        (0.0, oklcha(0.72, 0.16, 305.0, 1.0)),
                        (1.0, oklcha(0.52, 0.15, 250.0, 1.0)),
                    ],
                )
                .box_shadow(Shadow { y: 5.0, blur: 18.0, color: oklcha(0.65, 0.18, 295.0, 0.35), ..Shadow::default() })
                .center()
                .child(text("R").font(k.ty.ui_medium).color(c.text_inverse)),
        )
        .child(
            col().gap(1.0)
                .child(text("RUNEMAXX").font(micro(k)).color(c.text_base))
                .child(text("AGENTIC STUDIO").font(k.ty.small).color(c.text_faint)),
        )
}

fn status_pill(s: &State, k: &Kit) -> El {
    let c = &k.c;
    let busy = s.busy;
    let dot = if busy { neon(k, 305.0) } else { oklcha(0.72, 0.12, 155.0, 0.9) };
    row()
        .key("status-pill")
        .max_w(420.0)
        .padding(6.0)
        .px(12.0)
        .gap(8.0)
        .items_center()
        .radius(999.0)
        .fill(k.alpha(c.layer_02, 0.72))
        .border(1.0, k.alpha(c.border_base, 0.7))
        .child(
            el().size(7.0, 7.0).radius(4.0).fill(dot)
                .box_shadow(Shadow { blur: 10.0, color: dot, ..Shadow::default() }),
        )
        .child(text(status_text(s)).font(k.ty.small).color(if busy { c.text_base } else { c.text_muted }).truncate_middle())
}

fn status_text(s: &State) -> String {
    if s.provider.is_empty() {
        s.status.clone()
    } else {
        format!("{} · {} · {}", s.status, s.provider, s.model)
    }
}

fn sidebar(s: &State, k: &Kit) -> El {
    let c = &k.c;
    let mut list = col()
        .key("session-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(7.0)
        .scroll(ScrollSpec::stick_bottom());

    for session in &s.sessions {
        list = list.child(session_row(session, s.selected == session.id, k));
    }

    col()
        .key("sidebar")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(14.0)
        .gap(14.0)
        .fill(k.alpha(c.layer_01, 0.88))
        .backdrop_blur(20.0)
        .border_gradient(1.0, k.alpha(c.white, 0.12), k.alpha(c.border_base, 0.45))
        .child(brand(k))
        .child(
            row().key("sessions-caption").w_full().items_center()
                .child(text("SESSIONS").font(micro(k)).color(c.text_faint))
                .child(row().grow(1.0))
                .child(text(format!("{:02}", s.sessions.len())).font(k.ty.small).color(c.text_muted)),
        )
        .child(list)
        .child(
            Button::new("+  New session")
                .variant(ButtonVariant::Outline)
                .control_size(ControlSize::Small)
                .on_press(new_session)
                .build(k)
                .key("new-session")
                .w_full(),
        )
}

fn session_row(session: &SessionMeta, selected: bool, k: &Kit) -> El {
    let c = &k.c;
    let id = session.id.clone();
    let close_id = session.id.clone();
    let accent = if session.running {
        neon(k, 305.0)
    } else if selected {
        k.alpha(c.text_accent, 0.9)
    } else {
        k.alpha(c.text_faint, 0.7)
    };
    row()
        .key(format!("session-{}", session.id))
        .w_full()
        .min_h(56.0)
        .padding(10.0)
        .gap(10.0)
        .items_center()
        .fill(if selected { k.alpha(c.text_accent, 0.14) } else { k.alpha(c.layer_02, 0.5) })
        .border(1.0, if selected { k.alpha(c.text_accent, 0.42) } else { k.alpha(c.border_base, 0.55) })
        .radius(14.0)
        .continuous_corners()
        .shadow(6.0, 14.0, oklcha(0.0, 0.0, 0.0, 0.22))
        .on_press(move |s: &mut State| select_session(s, id.clone()))
        .child(
            el().size(8.0, 8.0).radius(4.0).fill(accent)
                .box_shadow(Shadow { blur: 9.0, color: accent, ..Shadow::default() }),
        )
        .child(
            col().grow(1.0).gap(3.0)
                .child(text(session.title.clone()).font(k.ty.small_medium).color(c.text_base).truncate_middle())
                .child(
                    text(if session.running { "running now".into() } else { session.preview.clone() })
                        .font(k.ty.small).color(c.text_faint).truncate_middle(),
                ),
        )
        .child(
            Button::new("×")
                .control_size(ControlSize::Small)
                .variant(ButtonVariant::Ghost)
                .on_press(move |s: &mut State| delete_session(s, close_id.clone()))
                .build(k)
                .key(format!("session-close-{}", session.id)),
        )
}

fn header(s: &State, k: &Kit) -> El {
    let c = &k.c;
    row()
        .key("header")
        .w_full()
        .h(44.0)
        .px(22.0)
        .gap(10.0)
        .items_center()
        .child(text("WORKSPACE").font(micro(k)).color(c.text_faint))
        .child(text(s.cwd.clone()).font(k.ty.mono).color(c.text_muted).truncate_middle())
        .child(row().grow(1.0))
        .child(
            row().key("agent-chip").padding(5.0).px(10.0).radius(999.0)
                .fill(k.alpha(c.layer_02, 0.55)).border(1.0, k.alpha(c.border_base, 0.5))
                .child(text("runemaxx · local").font(k.ty.small).color(c.text_muted)),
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
        .padding(14.0)
        .gap(10.0)
        .radius(18.0)
        .continuous_corners()
        .fill(k.alpha(c.layer_02, 0.72))
        .backdrop_blur(18.0)
        .border_gradient(1.0, k.alpha(c.white, 0.14), k.alpha(c.border_base, 0.5))
        .transition(Transition::offset(0.0, -8.0).combined(Transition::opacity()))
        .child(providers)
        .child(
            row().w_full().gap(8.0).items_center()
                .child(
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
                )
                .child(
                    Button::new("Save key").control_size(ControlSize::Small).on_press(save_api_key).build(k).key("save-key"),
                ),
        )
        .child(
            row().w_full().gap(8.0).items_center()
                .child(text("Auto-approve tools").font(k.ty.small).color(c.text_muted))
                .child(
                    Button::new(if s.auto_approve { "On" } else { "Off" })
                        .control_size(ControlSize::Small)
                        .variant(if s.auto_approve { ButtonVariant::Contrast } else { ButtonVariant::Neutral })
                        .on_press(toggle_auto_approve)
                        .build(k)
                        .key("auto-approve"),
                ),
        )
}

fn transcript(s: &State, k: &Kit) -> El {
    let c = &k.c;
    let mut inner = col()
        .key("transcript-inner")
        .w_full()
        .max_w(880.0)
        .padding(24.0)
        .gap(18.0);

    if s.messages.is_empty() {
        inner = inner.child(
            col().key("empty").w_full().padding(42.0).gap(12.0).center()
                .child(
                    el().size(58.0, 58.0).radius(20.0).continuous_corners().center()
                        .radial_gradient(
                            [0.5, 0.35],
                            [52.0, 44.0],
                            &[(0.0, neon(k, 305.0)), (0.55, neon(k, 255.0)), (1.0, Color::TRANSPARENT)],
                        )
                        .child(text("R").font(display(k)).color(c.text_inverse)),
                )
                .child(text("The studio is ready.").font(display(k)).color(c.text_base))
                .child(text("Tell runemaxx what to inspect, build, or verify.").font(k.ty.body).color(c.text_muted))
                .child(
                    row().gap(8.0)
                        .child(mini_chip("NATIVE TOOLS", k))
                        .child(mini_chip("APPROVAL GATES", k))
                        .child(mini_chip("LIVE DIFFS", k)),
                ),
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

fn mini_chip(label: &str, k: &Kit) -> El {
    let c = &k.c;
    row().key(format!("chip-{label}")).padding(5.0).px(10.0).radius(999.0)
        .fill(k.alpha(c.layer_02, 0.6)).border(1.0, k.alpha(c.border_base, 0.6))
        .child(text(label).font(micro(k)).color(c.text_muted))
}

fn message_view(message: &ChatMessage, index: usize, k: &Kit) -> El {
    let c = &k.c;
    let key = format!("msg-{index}");
    match message.role {
        Role::User => row()
            .key(key)
            .w_full()
            .justify_end()
            .child(
                col().key("user-bubble").max_w(620.0).padding(14.0).gap(6.0)
                    .corners([18.0, 18.0, 5.0, 18.0])
                    .linear_gradient(
                        PI,
                        &[
                            (0.0, k.alpha(c.text_accent, 0.24)),
                            (1.0, k.alpha(c.bg_accent, 0.42)),
                        ],
                    )
                    .border_gradient(1.0, k.alpha(c.white, 0.18), k.alpha(c.border_base, 0.35))
                    .box_shadow(Shadow { y: 10.0, blur: 26.0, color: oklcha(0.0, 0.0, 0.0, 0.28), ..Shadow::default() })
                    .child(text("YOU").font(micro(k)).color(c.text_muted))
                    .child(text(message.text.clone()).font(k.ty.body).color(c.text_base).wrap()),
            ),
        Role::Assistant => row()
            .key(key)
            .w_full()
            .gap(12.0)
            .child(
                el().size(28.0, 28.0).radius(10.0).continuous_corners().center()
                    .linear_gradient(
                        PI,
                        &[(0.0, neon(k, 305.0)), (1.0, oklcha(0.5, 0.16, 250.0, 1.0))],
                    )
                    .box_shadow(Shadow { blur: 18.0, color: neon(k, 295.0).alpha(0.3), ..Shadow::default() })
                    .child(text("R").font(k.ty.small_medium).color(c.text_inverse)),
            )
            .child(
                col().grow(1.0).gap(6.0)
                    .child(text("RUNEMAXX").font(micro(k)).color(c.text_muted))
                    .child(Markdown::new(message.text.clone()).streaming(message.streaming).build(k))
                    .child(if message.streaming { text("▍").font(k.ty.body).color(c.text_accent) } else { el_none() }),
            ),
        Role::Tool => {
            let failed = message.error.is_some();
            let status = if failed { "FAILED" } else { "OK" };
            let status_color = if failed { oklcha(0.68, 0.17, 25.0, 1.0) } else { oklcha(0.74, 0.13, 155.0, 1.0) };
            let mut card = col()
                .key(key)
                .w_full()
                .gap(8.0)
                .padding(12.0)
                .radius(16.0)
                .continuous_corners()
                .fill(k.alpha(c.layer_02, 0.48))
                .border(1.0, k.alpha(c.border_base, 0.55))
                .box_shadow(Shadow { y: 8.0, blur: 22.0, color: oklcha(0.0, 0.0, 0.0, 0.2), ..Shadow::default() })
                .child(
                    row().w_full().gap(8.0).items_center()
                        .child(el().size(6.0, 6.0).radius(3.0).fill(status_color))
                        .child(text("TOOL").font(micro(k)).color(c.text_faint))
                        .child(text(tool_label(&message.name)).font(k.ty.small_medium).color(c.text_base))
                        .child(row().grow(1.0))
                        .child(text(status).font(micro(k)).color(status_color)),
                );
            if message.args != Value::Null {
                card = card.child(text(compact_json(&message.args)).font(k.ty.mono).color(c.text_muted).wrap());
            }
            if let Some(error) = &message.error {
                card = card.child(text(error.clone()).font(k.ty.small).color(status_color).wrap().selectable(true));
            } else if let Some(result) = &message.result {
                card = card.child(text(compact_json(result)).font(k.ty.small).color(c.text_faint).wrap().max_lines(4));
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

fn compact_json(value: &Value) -> String {
    let text = serde_json::to_string(value).unwrap_or_default();
    if text.len() > 360 { format!("{}…", &text[..360]) } else { text }
}

fn approvals(s: &State, k: &Kit) -> El {
    if s.approvals.is_empty() {
        return el_none();
    }
    let c = &k.c;
    let mut list = col()
        .key("approvals")
        .w_full()
        .gap(10.0)
        .transition(Transition::offset(0.0, 12.0).combined(Transition::opacity()));

    for (index, approval) in s.approvals.iter().enumerate() {
        let approve_index = index;
        let deny_index = index;
        let always_index = index;
        list = list.child(
            col().key(format!("approval-{index}")).w_full().padding(16.0).gap(12.0)
                .radius(20.0).continuous_corners()
                .fill(k.alpha(c.layer_02, 0.9)).backdrop_blur(22.0)
                .border_gradient(1.0, neon(k, 305.0).alpha(0.65), k.alpha(c.border_base, 0.6))
                .box_shadow(Shadow { y: 18.0, blur: 46.0, color: oklcha(0.0, 0.0, 0.0, 0.46), ..Shadow::default() })
                .child(
                    row().w_full().items_center().gap(10.0)
                        .child(el().size(9.0, 9.0).radius(5.0).fill(neon(k, 305.0))
                            .box_shadow(Shadow { blur: 12.0, color: neon(k, 305.0), ..Shadow::default() }))
                        .child(text("PERMISSION GATE").font(micro(k)).color(c.text_faint))
                        .child(row().grow(1.0))
                        .child(row().padding(4.0).px(9.0).radius(999.0)
                            .fill(k.alpha(c.bg_accent, 0.28)).border(1.0, neon(k, 305.0).alpha(0.4))
                            .child(text(tool_label(&approval.tool)).font(k.ty.mono).color(c.text_accent))),
                )
                .child(text(approval.reason.clone()).font(display(k)).color(c.text_base).wrap())
                .child(
                    col().w_full().padding(10.0).radius(12.0).fill(k.alpha(c.bg_deep, 0.72))
                        .border(1.0, k.alpha(c.border_base, 0.5))
                        .child(text(approval.preview.clone()).font(k.ty.mono).color(c.text_muted).wrap().selectable(true)),
                )
                .child(
                    row().w_full().gap(8.0).justify_end()
                        .child(Button::new("Deny").variant(ButtonVariant::Danger).control_size(ControlSize::Small)
                            .on_press(move |s: &mut State| answer_approval(s, deny_index, false, false))
                            .build(k).key(format!("deny-{index}")))
                        .child(Button::new("Always").control_size(ControlSize::Small)
                            .on_press(move |s: &mut State| answer_approval(s, always_index, true, true))
                            .build(k).key(format!("approve-always-{index}")))
                        .child(Button::new("Approve").variant(ButtonVariant::Contrast).control_size(ControlSize::Small)
                            .on_press(move |s: &mut State| answer_approval(s, approve_index, true, false))
                            .build(k).key(format!("approve-{index}"))),
                ),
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
        .h(140.0)
        .gap(7.0)
        .padding(11.0)
        .radius(16.0)
        .continuous_corners()
        .fill(k.alpha(c.layer_02, 0.86)).backdrop_blur(18.0)
        .border_gradient(1.0, oklcha(0.68, 0.17, 25.0, 0.5), k.alpha(c.border_base, 0.6))
        .transition(Transition::offset(0.0, 10.0).combined(Transition::opacity()))
        .child(
            row().key("diagnostics-header").w_full().gap(8.0).items_center()
                .child(text("DIAGNOSTICS").font(micro(k)).color(oklcha(0.68, 0.17, 25.0, 1.0)))
                .child(row().grow(1.0))
                .child(
                    Button::new("Copy all").control_size(ControlSize::Small)
                        .on_press_tx(|s: &mut State, tx| {
                            tx.copy(diagnostics_text(s));
                            s.status = "Diagnostics copied".into();
                        })
                        .build(k).key("copy-diagnostics"),
                )
                .child(
                    Button::new("Clear").control_size(ControlSize::Small).variant(ButtonVariant::Ghost)
                        .on_press(clear_diagnostics).build(k).key("clear-diagnostics"),
                ),
        )
        .child(
            col().key("diagnostics-log").w_full().h(88.0).min_h(0.0).scroll(ScrollSpec::stick_bottom())
                .child(text(diagnostics_text(s)).font(k.ty.mono).color(c.text_muted).wrap().selectable(true)),
        )
}

fn composer(s: &State, k: &Kit) -> El {
    let c = &k.c;
    row()
        .key("composer-dock")
        .w_full()
        .px(20.0)
        .pt(8.0)
        .pb(18.0)
        .justify_center()
        .child(
            col().key("composer-box").w_full().max_w(880.0).padding(12.0).gap(8.0)
                .radius(22.0).continuous_corners()
                .fill(k.alpha(c.layer_02, 0.78)).backdrop_blur(24.0)
                .border_gradient(1.0, k.alpha(c.white, 0.17), k.alpha(c.border_base, 0.45))
                .box_shadow(Shadow { y: 16.0, blur: 42.0, color: oklcha(0.0, 0.0, 0.0, 0.42), ..Shadow::default() })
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
                        .key("composer"),
                )
                .child(
                    row().w_full().items_center().justify_between()
                        .child(text("ENTER TO SEND · SHIFT+ENTER FOR NEWLINE").font(micro(k)).color(c.text_faint))
                        .child(
                            Button::new(if s.busy { "Stop" } else { "Send" })
                                .variant(if s.busy { ButtonVariant::Danger } else { ButtonVariant::Submit })
                                .control_size(ControlSize::Small)
                                .on_press_tx(|s: &mut State, tx| {
                                    if s.busy { stop(s); } else { send_prompt(s, tx); }
                                })
                                .build(k)
                                .key("send"),
                        ),
                ),
        )
}

fn diff_pane(s: &State, k: &Kit) -> El {
    let c = &k.c;
    let path = s.diff.as_ref().map(|d| d.path.clone()).unwrap_or_default();
    col()
        .key("diff-pane")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(k.alpha(c.bg_base, 0.94))
        .linear_gradient(
            PI,
            &[(0.0, k.alpha(c.layer_01, 0.65)), (1.0, k.alpha(c.bg_base, 0.95))],
        )
        .child(
            row().key("diff-header").w_full().h(56.0).px(16.0).gap(10.0).items_center()
                .child(text("DIFF INSPECTOR").font(micro(k)).color(c.text_faint))
                .child(mini_chip(&path, k))
                .child(row().grow(1.0))
                .child(Button::new("Close").control_size(ControlSize::Small).variant(ButtonVariant::Ghost)
                    .on_press(close_diff).build(k).key("close-diff")),
        )
        .child(
            DiffView::new(
                |s: &State| &s.diff.as_ref().expect("diff panel requires a diff").state,
                |s: &mut State| &mut s.diff.as_mut().expect("diff panel requires a diff").state,
            )
            .build(s, k),
        )
}
