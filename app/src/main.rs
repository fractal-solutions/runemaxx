mod bridge;
mod protocol;
mod state;
mod theme;
mod view;

use bridge::Bridge;
use rune::AppSpec;
use serde_json::json;
use state::{push_diagnostic, seed_approval, seed_chat, seed_controls, seed_diff, State};

fn seed_light(state: &mut State) {
    seed_chat(state);
    state.dark = false;
}

fn seed_approval_light(state: &mut State) {
    seed_approval(state);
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
            ("controls", seed_controls as fn(&mut State)),
            ("diff", seed_diff as fn(&mut State)),
        ],
        ..AppSpec::new("runemaxx · Agentic Studio", (1180.0, 760.0), State::default, view::view)
    }
}

fn main() {
    // Headless snapshots do not need a live agent process; scenes seed their own state.
    let headless = std::env::args().any(|arg| {
        ["--snap", "--tree", "--script", "--trace", "--video", "--list-scenes", "--frames"]
            .iter()
            .any(|flag| arg.starts_with(flag))
    });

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
