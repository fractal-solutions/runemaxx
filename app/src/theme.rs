//! Theme choice for the native UI. Kept out of `state.rs` so the view state stays small.
use rune::prefs::Prefs;

const APP_ID: &str = "dev.runemaxx.studio";
const KEY: &str = "dark";

/// `RUNEMAX_THEME=light` wins; otherwise use the saved choice, defaulting to dark.
pub fn load_dark() -> bool {
    match std::env::var("RUNEMAX_THEME").ok().as_deref() {
        Some("light") => false,
        Some("dark") => true,
        _ => Prefs::open(APP_ID).get(KEY).unwrap_or(true),
    }
}

/// Save on a click, not during frames. A failure leaves the in-memory choice intact.
pub fn save_dark(dark: bool) {
    let mut prefs = Prefs::open(APP_ID);
    let _ = prefs.set(KEY, &dark);
}
