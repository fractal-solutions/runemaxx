//! MaxxUI v0 renderer: turn an allowlisted surface into native Rune widgets.
//!
//! The agent sends data, never markup or code. Every component and property is
//! validated on the agent side; this renderer still degrades to a compact
//! fallback instead of panicking on malformed or truncated state.

use std::collections::HashMap;

use rune::{Color, El, TextEdit, TextStyle, col, el, row, text};
use rune_kit::{
    Button, ButtonVariant, Checkbox, ControlSize, Divider, Kit, Progress, Slider, TextArea,
    TextInput,
};
use serde_json::{Value, json};

use crate::state::{State, send_ui_action};

const MAX_DEPTH: usize = 12;
const MAX_ROWS: usize = 100;

struct Renderer<'a> {
    surface_id: String,
    title: String,
    revision: u64,
    components: HashMap<&'a str, &'a Value>,
    data: &'a Value,
    state: &'a State,
    k: &'a Kit,
}

impl<'a> Renderer<'a> {
    fn new(surface: &'a Value, state: &'a State, k: &'a Kit) -> Self {
        let surface_id = surface.get("surfaceId").and_then(Value::as_str).unwrap_or("ui").to_owned();
        let title = surface.get("title").and_then(Value::as_str).unwrap_or("Interactive result").to_owned();
        let revision = surface.get("revision").and_then(Value::as_u64).unwrap_or(1);
        let data = surface.get("data").unwrap_or(&Value::Null);
        let mut components = HashMap::new();
        if let Some(items) = surface.get("components").and_then(Value::as_array) {
            for item in items {
                if let Some(id) = item.get("id").and_then(Value::as_str) {
                    components.insert(id, item);
                }
            }
        }
        Renderer { surface_id, title, revision, components, data, state, k }
    }

    fn component(&self, id: &str, depth: usize) -> El {
        if depth > MAX_DEPTH {
            return self.fallback("This surface is nested too deeply.");
        }
        let Some(component) = self.components.get(id).copied() else {
            return self.fallback(&format!("Missing component: {id}"));
        };
        match component.get("component").and_then(Value::as_str).unwrap_or("") {
            "Card" => self.card(id, component, depth),
            "Column" => self.column(component, depth),
            "Row" => self.row(component, depth),
            "Divider" => Divider::horizontal().build(self.k),
            "Text" => self.text(component),
            "Badge" => self.badge(component),
            "Stat" => self.stat(component),
            "KeyValue" => self.key_value(component),
            "Table" => self.table(component),
            "Progress" => self.progress(component),
            "Callout" => self.callout(component),
            "Button" => self.button(id, component),
            "TextField" => self.text_field(id, component),
            "Checkbox" => self.checkbox(id, component),
            "Select" => self.select(id, component),
            "Slider" => self.slider(id, component),
            other => self.fallback(&format!("Unsupported component: {other}")),
        }
    }

    fn fallback(&self, message: &str) -> El {
        col()
            .padding(10.0)
            .radius(8.0)
            .gap(4.0)
            .fill(self.k.c.layer_03)
            .border(1.0, self.k.c.border_base)
            .child(text("SURFACE PREVIEW").font(self.label_font()).color(self.dim()))
            .child(text(message.to_owned()).font(self.k.ty.small).color(self.soft()).wrap())
    }

    fn card(&self, id: &str, component: &Value, depth: usize) -> El {
        let mut card = col().w_full().min_w(0.0).gap(self.gap(component.get("gap")));
        if id != "root" {
            card = card
                .padding(10.0)
                .radius(8.0)
                .fill(self.k.c.layer_03)
                .border(1.0, self.k.c.border_base);
        }
        if let Some(title) = component.get("title") {
            card = card.child(
                text(self.value_text(Some(title)))
                    .font(self.k.ty.small_medium)
                    .color(self.ink())
                    .wrap(),
            );
        }
        if let Some(child) = component.get("child").and_then(Value::as_str) {
            card = card.child(self.component(child, depth + 1));
        } else if let Some(children) = component.get("children").and_then(Value::as_array) {
            for child in children.iter().filter_map(Value::as_str) {
                card = card.child(self.component(child, depth + 1));
            }
        }
        card
    }

    fn column(&self, component: &Value, depth: usize) -> El {
        let mut column = col()
            .w_full()
            .min_w(0.0)
            .gap(self.gap(component.get("gap")))
            .items_start();
        column = match component.get("align").and_then(Value::as_str) {
            Some("center") => column.items_center(),
            Some("right") => column.items_end(),
            _ => column,
        };
        for child in component.get("children").and_then(Value::as_array).into_iter().flatten() {
            if let Some(id) = child.as_str() {
                column = column.child(self.component(id, depth + 1));
            }
        }
        column
    }

    fn row(&self, component: &Value, depth: usize) -> El {
        let mut line = row()
            .w_full()
            .min_w(0.0)
            .gap(self.gap(component.get("gap")))
            .items_start();
        line = match component.get("align").and_then(Value::as_str) {
            Some("center") => line.justify_center(),
            Some("right") => line.justify_end(),
            _ => line,
        };
        for child in component.get("children").and_then(Value::as_array).into_iter().flatten() {
            if let Some(id) = child.as_str() {
                line = line.child(self.row_item(id, depth + 1));
            }
        }
        line
    }

    /// Text-like children share the row; buttons and compact controls keep their width.
    fn row_item(&self, id: &str, depth: usize) -> El {
        let flexible = self.components.get(id).and_then(|c| c.get("component")).and_then(Value::as_str)
            .is_some_and(|kind| matches!(kind, "Text" | "Stat" | "KeyValue" | "Table" | "Progress" | "Callout" | "TextField"));
        if flexible {
            col().grow(1.0).min_w(0.0).child(self.component(id, depth))
        } else {
            self.component(id, depth)
        }
    }

    fn text(&self, component: &Value) -> El {
        let value = self.value_text(component.get("text"));
        let variant = component.get("variant").and_then(Value::as_str).unwrap_or("body");
        let style = match variant {
            "title" => TextStyle::new((17.0 * self.k.ty.ui.size / 13.0).round(), 650.0),
            "muted" => self.k.ty.small,
            _ => self.k.ty.body,
        };
        let color = if variant == "muted" { self.soft() } else { self.ink() };
        text(value).font(style).color(color).w_full().min_w(0.0).wrap()
    }

    fn badge(&self, component: &Value) -> El {
        let (bg, fg, border) = self.tone(component.get("tone").and_then(Value::as_str).unwrap_or("neutral"));
        row()
            .h(18.0)
            .px(6.0)
            .radius(4.0)
            .items_center()
            .fill(bg)
            .border(1.0, border)
            .child(text(self.value_text(component.get("text"))).font(self.k.ty.text_xsmall_medium).color(fg))
    }

    fn stat(&self, component: &Value) -> El {
        let (bg, fg, _) = self.tone(component.get("tone").and_then(Value::as_str).unwrap_or("neutral"));
        let mut stat = col()
            .padding(10.0)
            .gap(2.0)
            .radius(8.0)
            .fill(if component.get("tone").is_some() { bg } else { self.k.c.layer_03 })
            .child(text(self.value_text(component.get("label"))).font(self.label_font()).color(self.dim()))
            .child(
                text(self.value_text(component.get("value")))
                    .font(TextStyle::new((19.0 * self.k.ty.ui.size / 13.0).round(), 650.0))
                    .color(if component.get("tone").is_some() { fg } else { self.ink() }),
            );
        if component.get("delta").is_some() {
            stat = stat.child(text(self.value_text(component.get("delta"))).font(self.k.ty.text_xsmall).color(self.soft()));
        }
        stat
    }

    fn key_value(&self, component: &Value) -> El {
        let mut list = col().w_full().min_w(0.0).gap(5.0);
        if let Some(title) = component.get("title") {
            list = list.child(text(self.value_text(Some(title))).font(self.label_font()).color(self.dim()));
        }
        for item in self.resolve(component.get("items")).and_then(Value::as_array).into_iter().flatten() {
            let label = self.value_text(item.get("label"));
            let value = self.value_text(item.get("value"));
            list = list.child(
                row().w_full().min_w(0.0).gap(10.0).items_start()
                    .child(text(label).font(self.k.ty.small).color(self.soft()).w(124.0).shrink())
                    .child(text(value).font(self.k.ty.small_medium).color(self.ink()).grow(1.0).min_w(0.0).wrap()),
            );
        }
        list
    }

    fn table(&self, component: &Value) -> El {
        let columns = self.resolve(component.get("columns")).and_then(Value::as_array).cloned().unwrap_or_default();
        let rows = self.resolve(component.get("rows")).and_then(Value::as_array).cloned().unwrap_or_default();
        let mut table = col()
            .w_full()
            .min_w(0.0)
            .gap(0.0)
            .radius(8.0)
            .border(1.0, self.k.c.border_base)
            .fill(self.k.c.layer_01);
        if let Some(title) = component.get("title") {
            table = table.child(
                row().w_full().px(10.0).py(7.0).fill(self.k.c.layer_03)
                    .child(text(self.value_text(Some(title))).font(self.label_font()).color(self.dim())),
            );
        }
        let mut header = row().w_full().min_w(0.0).gap(8.0).px(10.0).py(6.0).fill(self.k.c.layer_03);
        for column in &columns {
            header = header.child(
                col().grow(1.0).min_w(0.0).child(
                    text(self.value_text(column.get("label")))
                        .font(self.label_font())
                        .color(self.dim())
                        .wrap(),
                ),
            );
        }
        table = table.child(header);
        if rows.is_empty() {
            let empty = component.get("empty").map(|value| self.value_text(Some(value))).unwrap_or_else(|| "No rows".into());
            table = table.child(
                row().w_full().px(10.0).py(10.0)
                    .child(text(empty).font(self.k.ty.small).color(self.dim()).wrap()),
            );
        } else {
            for (index, item) in rows.iter().take(MAX_ROWS).enumerate() {
                let mut line = row().w_full().min_w(0.0).gap(8.0).px(10.0).py(6.0);
                if index % 2 == 1 {
                    line = line.fill(self.k.c.layer_02);
                }
                for column in &columns {
                    let key = column.get("key").and_then(Value::as_str).unwrap_or("");
                    line = line.child(
                        col().grow(1.0).min_w(0.0).child(
                            text(self.value_text(item.get(key)))
                                .font(self.k.ty.small)
                                .color(self.ink())
                                .wrap(),
                        ),
                    );
                }
                table = table.child(line);
            }
        }
        table
    }

    fn progress(&self, component: &Value) -> El {
        let raw = self.number(component.get("value")).unwrap_or(0.0);
        let max = self.number(component.get("max")).unwrap_or(1.0);
        let value = if max > 1.0 {
            raw / max
        } else if raw > 1.0 {
            raw / 100.0
        } else {
            raw
        } as f32;
        let mut progress = Progress::new(Some(value));
        if let Some(label) = component.get("label") {
            progress = progress.label(self.value_text(Some(label)));
        }
        if component.get("showValue").and_then(Value::as_bool).unwrap_or(false) {
            progress = progress.show_value();
        }
        progress.build(self.k)
    }

    fn callout(&self, component: &Value) -> El {
        let (bg, fg, border) = self.tone(component.get("tone").and_then(Value::as_str).unwrap_or("info"));
        let mut callout = col()
            .w_full()
            .min_w(0.0)
            .padding(10.0)
            .gap(4.0)
            .radius(8.0)
            .fill(bg)
            .border(1.0, border);
        if let Some(title) = component.get("title") {
            callout = callout.child(text(self.value_text(Some(title))).font(self.k.ty.small_medium).color(fg));
        }
        let body = if component.get("text").is_some() {
            self.value_text(component.get("text"))
        } else {
            component.get("child").and_then(Value::as_str)
                .and_then(|child| self.components.get(child))
                .map(|child| self.value_text(child.get("text")))
                .unwrap_or_default()
        };
        callout.child(text(body).font(self.k.ty.small).color(fg).wrap())
    }

    fn button(&self, id: &str, component: &Value) -> El {
        let label = component.get("label")
            .map(|label| self.value_text(Some(label)))
            .filter(|label| !label.is_empty())
            .or_else(|| {
                component.get("child").and_then(Value::as_str)
                    .and_then(|child| self.components.get(child))
                    .map(|child| self.value_text(child.get("text")))
                    .filter(|label| !label.is_empty())
            })
            .unwrap_or_else(|| "Run".into());
        let variant = match component.get("variant").and_then(Value::as_str) {
            Some("primary") => ButtonVariant::Contrast,
            Some("danger") => ButtonVariant::Danger,
            Some("ghost") => ButtonVariant::Ghost,
            _ => ButtonVariant::Outline,
        };
        let disabled = component.get("disabled").and_then(Value::as_bool).unwrap_or(false);
        let mut button = Button::new(label)
            .control_size(ControlSize::Small)
            .variant(variant)
            .disabled(disabled);
        if let Some(action) = self.action_for(id, component) {
            button = button.on_press(move |s: &mut State| send_ui_action(s, action.clone()));
        } else {
            button = button.disabled(true);
        }
        button.build(self.k).key(format!("ui-button-{}-{id}", self.surface_id))
    }

    fn text_field(&self, id: &str, component: &Value) -> El {
        let key = format!("{}:{}:{}", self.surface_id, id, self.revision);
        let value = self.value_text(component.get("value"));
        let edit = self.state.surface_edits.get(&key).cloned().unwrap_or_else(|| TextEdit::new(&value));
        let initial = value;
        let edit_key = key.clone();
        let multiline = component.get("multiline").and_then(Value::as_bool).unwrap_or(false);
        let mut input = if multiline {
            TextArea::new(&edit)
                .label(self.value_text(component.get("label")))
                .placeholder(self.value_text(component.get("placeholder")))
                .on_edit(move |s: &mut State| {
                    let initial = initial.clone();
                    s.surface_edits.entry(edit_key.clone()).or_insert_with(|| TextEdit::new(&initial))
                })
                .build(self.k)
        } else {
            TextInput::new(&edit)
                .label(self.value_text(component.get("label")))
                .placeholder(self.value_text(component.get("placeholder")))
                .on_edit(move |s: &mut State| {
                    let initial = initial.clone();
                    s.surface_edits.entry(edit_key.clone()).or_insert_with(|| TextEdit::new(&initial))
                })
                .build(self.k)
        };
        input = input.w_full().min_w(0.0);
        let mut wrap = col().w_full().min_w(0.0).gap(6.0).child(input);
        if let Some(action) = self.action_for(id, component) {
            let button_key = key;
            wrap = wrap.child(
                Button::new("Apply")
                    .control_size(ControlSize::Small)
                    .variant(ButtonVariant::Contrast)
                    .on_press(move |s: &mut State| {
                        let mut action = action.clone();
                        if let Some(edit) = s.surface_edits.get(&button_key) {
                            if action.get("context").is_some_and(Value::is_object) {
                                action["context"]["value"] = json!(edit.text);
                            }
                        }
                        send_ui_action(s, action);
                    })
                    .build(self.k)
                    .key(format!("ui-field-apply-{}-{id}", self.surface_id)),
            );
        }
        wrap
    }

    fn checkbox(&self, id: &str, component: &Value) -> El {
        let checked = self.resolve(component.get("checked")).and_then(Value::as_bool).unwrap_or(false);
        let mut checkbox = Checkbox::new(checked).label(self.value_text(component.get("label")));
        if let Some(action) = self.action_for(id, component) {
            checkbox = checkbox.on_toggle(move |s: &mut State| {
                let mut action = action.clone();
                if action.get("context").is_some_and(Value::is_object) {
                    action["context"]["checked"] = json!(!checked);
                }
                send_ui_action(s, action);
            });
        } else {
            checkbox = checkbox.disabled(true);
        }
        checkbox.build(self.k)
    }

    fn select(&self, id: &str, component: &Value) -> El {
        let current = self.value_text(component.get("value"));
        let action = self.action_for(id, component);
        let mut group = col().w_full().min_w(0.0).gap(5.0);
        if component.get("label").is_some() {
            group = group.child(text(self.value_text(component.get("label"))).font(self.label_font()).color(self.dim()));
        }
        let mut options = row().w_full().min_w(0.0).gap(5.0).items_center();
        for (index, option) in self.resolve(component.get("options")).and_then(Value::as_array).into_iter().flatten().enumerate() {
            let label = self.value_text(option.get("label"));
            let option_value = option.get("value").cloned().unwrap_or(Value::Null);
            let option_text = self.value_text(option.get("value"));
            let selected = option_text == current;
            let mut button = Button::new(label)
                .control_size(ControlSize::Small)
                .variant(if selected { ButtonVariant::Contrast } else { ButtonVariant::Outline });
            if let Some(action) = action.clone() {
                button = button.on_press(move |s: &mut State| {
                    let mut action = action.clone();
                    if action.get("context").is_some_and(Value::is_object) {
                        action["context"]["value"] = option_value.clone();
                    }
                    send_ui_action(s, action);
                });
            } else {
                button = button.disabled(true);
            }
            options = options.child(button.build(self.k).key(format!("ui-select-{}-{id}-{index}", self.surface_id)));
        }
        group.child(options)
    }

    fn slider(&self, id: &str, component: &Value) -> El {
        let value = self.number(component.get("value")).unwrap_or(0.0) as f32;
        let min = self.number(component.get("min")).unwrap_or(0.0) as f32;
        let max = self.number(component.get("max")).unwrap_or(100.0) as f32;
        let step = self.number(component.get("step")).unwrap_or(1.0) as f32;
        let label = self.value_text(component.get("label"));
        let mut slider = Slider::new(format!("{}:{}:{}", self.surface_id, id, self.revision), value)
            .range(min..=max)
            .step(step)
            .label(label);
        if let Some(action) = self.action_for(id, component) {
            slider = slider.on_change(move |s: &mut State, value: f32, done: bool| {
                if !done {
                    return;
                }
                let mut action = action.clone();
                if action.get("context").is_some_and(Value::is_object) {
                    action["context"]["value"] = json!(value);
                }
                send_ui_action(s, action);
            });
        }
        slider.build(self.k)
    }

    fn action_for(&self, id: &str, component: &Value) -> Option<Value> {
        let event = component.get("action")?.get("event")?;
        let name = event.get("name")?.as_str()?;
        let context = event.get("context").cloned().unwrap_or_else(|| json!({}));
        let mut action = json!({
            "name": name,
            "surfaceId": self.surface_id,
            "sourceComponentId": id,
            "revision": self.revision,
            "context": context,
        });
        if let Some(user_message) = event.get("userMessage").and_then(Value::as_str) {
            action["userMessage"] = json!(user_message);
        }
        Some(action)
    }

    fn resolve<'b>(&'b self, value: Option<&'b Value>) -> Option<&'b Value> {
        let value = value?;
        if let Some(path) = value.get("@path").and_then(Value::as_str) {
            self.data.pointer(path)
        } else {
            Some(value)
        }
    }

    fn value_text(&self, value: Option<&Value>) -> String {
        let Some(value) = self.resolve(value) else { return String::new() };
        let text = match value {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            Value::Bool(value) => value.to_string(),
            Value::Null => String::new(),
            Value::Array(items) => items.iter().map(|item| self.value_text(Some(item))).collect::<Vec<_>>().join(", "),
            Value::Object(_) => serde_json::to_string(value).unwrap_or_default(),
        };
        text.chars().take(4000).collect()
    }

    fn number(&self, value: Option<&Value>) -> Option<f64> {
        let value = self.resolve(value)?;
        value.as_f64().or_else(|| value.as_str().and_then(|text| text.parse().ok()))
    }

    fn gap(&self, value: Option<&Value>) -> f32 {
        value.and_then(Value::as_f64).unwrap_or(8.0).clamp(0.0, 32.0) as f32
    }

    fn label_font(&self) -> TextStyle {
        TextStyle::new((10.0 * self.k.ty.ui.size / 13.0).round().max(9.0), 700.0)
            .tracking(1.1 * (self.k.ty.ui.size / 13.0))
    }

    fn ink(&self) -> Color { self.k.c.text_base }
    fn soft(&self) -> Color { self.k.c.text_muted }
    fn dim(&self) -> Color { self.k.c.text_faint }
    fn accent(&self) -> Color { self.k.c.text_accent }

    fn tone(&self, tone: &str) -> (Color, Color, Color) {
        let colors = match tone {
            "success" => self.k.c.success,
            "warn" => self.k.c.warning,
            "danger" => self.k.c.danger,
            "info" => self.k.c.info,
            _ => return (self.k.c.layer_03, self.k.c.text_muted, self.k.c.border_base),
        };
        (colors.bg, colors.fg, colors.border)
    }
}

/// Render a whole surface, including its compact header and fallback state.
pub fn render(surface: &Value, state: &State, k: &Kit) -> El {
    let renderer = Renderer::new(surface, state, k);
    if renderer.components.is_empty() {
        return renderer.fallback("This surface has no components.");
    }
    let header = row()
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .items_center()
        .child(el().size(7.0, 7.0).radius(4.0).fill(renderer.accent()))
        .child(text("MAXX UI").font(renderer.label_font()).color(renderer.dim()))
        .child(
            text(renderer.title.clone())
                .font(renderer.k.ty.small_medium)
                .color(renderer.ink())
                .truncate_middle()
                .shrink(),
        )
        .child(row().grow(1.0))
        .child(text(format!("REV {}", renderer.revision)).font(renderer.label_font()).color(renderer.dim()));

    let body = renderer.component("root", 1);
    col()
        .key(format!("ui-surface-{}", renderer.surface_id))
        .role("region")
        .label(renderer.title.clone())
        .w_full()
        .min_w(0.0)
        .gap(8.0)
        .padding(12.0)
        .radius(10.0)
        .fill(k.c.layer_02)
        .border(1.0, k.c.border_base)
        .child(header)
        .child(body)
}
