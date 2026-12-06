#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod agent_ui;
mod bridge;
mod protocol;
mod state;
mod theme;
mod view;

use bridge::Bridge;
use rune::{AppSpec, ImageCache, Waker};
use serde_json::json;
use state::{
    push_diagnostic, seed_approval, seed_chat, seed_controls, seed_delete, seed_diff,
    seed_processes, seed_ui, seed_ui_calc, ChatMessage, Role, State, TurnPhase,
};

/// Full logo for in-app branding (splash, sidebar, titlebar).
const ICON: &[u8] = include_bytes!("../assets/maxx-icon.png");
/// Compact "M" mark for the OS taskbar / window icon where small sizes need clarity.
const ICON_MARK: &[u8] = include_bytes!("../assets/maxx-mark.png");

fn setup_logo(state: &mut State, waker: Waker) {
    let cache = ImageCache::new(waker);
    let logo = cache.load(ICON);
    if let Err(error) = logo.wait() {
        push_diagnostic(state, format!("Maxx logo failed to load: {error:?}"));
        return;
    }
    state.logo_cache = Some(cache);
    state.logo = Some(logo);
}

fn seed_light(state: &mut State) {
    seed_chat(state);
    state.dark = false;
}

fn seed_approval_light(state: &mut State) {
    seed_approval(state);
    state.dark = false;
}

fn seed_failure(state: &mut State) {
    seed_chat(state);
    state.phase = TurnPhase::Failed;
    state.can_retry = true;
    state.busy = false;
    state.status = "Stopped after a connection timeout. Nothing is running. Use Retry to replay the same request, or Send to start a new one.".into();
    state.messages.push(ChatMessage {
        id: "failed".into(),
        role: Role::Assistant,
        text: "Error: ETIMEDOUT: Unable to connect. Is the computer able to access the url?".into(),
        ..ChatMessage::new("failed".into(), Role::Assistant)
    });
    push_diagnostic(state, "Turn stopped (timeout): ETIMEDOUT: Unable to connect. Is the computer able to access the url?");
}

fn seed_failure_light(state: &mut State) {
    seed_failure(state);
    state.dark = false;
}

fn spec() -> AppSpec<State> {
    AppSpec {
        fonts: rune_theme_opencode::FONTS,
        families: rune_theme_opencode::FAMILIES,
        scenes: &[
            ("chat", seed_chat as fn(&mut State)),
            ("light", seed_light as fn(&mut State)),
            ("approval", seed_approval as fn(&mut State)),
            ("approval-light", seed_approval_light as fn(&mut State)),
            ("failure", seed_failure as fn(&mut State)),
            ("failure-light", seed_failure_light as fn(&mut State)),
            ("controls", seed_controls as fn(&mut State)),
            ("processes", seed_processes as fn(&mut State)),
            ("delete", seed_delete as fn(&mut State)),
            ("diff", seed_diff as fn(&mut State)),
            ("ui", seed_ui as fn(&mut State)),
            ("ui-calc", seed_ui_calc as fn(&mut State)),
        ],
        setup: Some(setup_logo),
        ..AppSpec::new("Maxx · Agentic Studio", (1180.0, 760.0), State::default, view::view)
    }
}

fn main() {
    // Headless snapshots do not need a live agent process; scenes seed their own state.
    let headless = std::env::args().any(|arg| {
        ["--snap", "--tree", "--script", "--trace", "--video", "--list-scenes", "--frames"]
            .iter()
            .any(|flag| arg.starts_with(flag))
    });

    // Rune applies this to the title bar, taskbar and Alt+Tab. It must happen before run(),
    // while the window is still being created. Use the compact M mark for small-size clarity.
    if !headless {
        if let Err(error) = rune::set_app_icon(ICON_MARK) {
            eprintln!("[runemaxx] app icon: {error}");
        }
    }

    let app = rune::App::new(spec());
    if !headless {
        let handle = app.handle();
        match Bridge::start(handle.clone()) {
            Ok(bridge) => {
                let state_bridge = bridge.clone();
                handle.update(move |state, _tx| state.bridge = Some(state_bridge));
                bridge.request("initialize", json!({}));
                bridge.request("session.list", json!({}));
                bridge.request("workspace.list", json!({}));
                bridge.request("process.list", json!({}));
                bridge.request("mcp.list", json!({}));
                let tick = handle.clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    tick.update(|state, _tx| {
                        if state.show_processes && state.processes.iter().any(|p| p.status == "running") {
                            if let Some(bridge) = &state.bridge {
                                bridge.request("process.list", json!({}));
                            }
                        }
                    });
                });
            }
            Err(error) => {
                handle.update(move |state, _tx| {
                    let message = format!("Bridge error: {error}");
                    push_diagnostic(state, &message);
                    state.status = message;
                    state.busy = false;
                });
            }
        }
    }
    app.run();
}
