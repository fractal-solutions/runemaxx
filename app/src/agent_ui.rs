//! MaxxUI v0 renderer: turn an allowlisted surface into native Rune widgets.
//!
//! The agent sends data, never markup or code. Every component and property is
//! validated on the agent side; this renderer still degrades to a compact
//! fallback instead of panicking on malformed or truncated state.

use std::collections::{HashMap, HashSet};

use rune::{Color, El, LineCap, Shape, TextEdit, TextStyle, canvas, col, el, row, text};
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
    /// Components owned by Tabs items. They render only through the selected tab.
    panel_ids: HashSet<&'a str>,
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
        let mut panel_ids = HashSet::new();
        if let Some(items) = surface.get("components").and_then(Value::as_array) {
            for item in items {
                if let Some(id) = item.get("id").and_then(Value::as_str) {
                    components.insert(id, item);
                }
                if item.get("component").and_then(Value::as_str) == Some("Tabs") {
                    for tab in item.get("items").and_then(Value::as_array).into_iter().flatten() {
                        if let Some(panel) = tab.get("child").and_then(Value::as_str) {
                            panel_ids.insert(panel);
                        }
                    }
                }
            }
        }
        Renderer { surface_id, title, revision, components, panel_ids, data, state, k }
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
            "Chart" => self.chart(component),
            "Tabs" => self.tabs(id, component, depth),
            "Display" => self.display(id, component),
            "Keypad" => self.keypad(id, component),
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
            if !self.panel_ids.contains(child) {
                card = card.child(self.component(child, depth + 1));
            }
        } else if let Some(children) = component.get("children").and_then(Value::as_array) {
            for child in children.iter().filter_map(Value::as_str) {
                if !self.panel_ids.contains(child) {
                    card = card.child(self.component(child, depth + 1));
                }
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
                if !self.panel_ids.contains(id) {
                    column = column.child(self.component(id, depth + 1));
                }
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
                if !self.panel_ids.contains(id) {
                    line = line.child(self.row_item(id, depth + 1));
                }
            }
        }
        line
    }

    /// Text-like children share the row; buttons and compact controls keep their width.
    fn row_item(&self, id: &str, depth: usize) -> El {
        let flexible = self.components.get(id).and_then(|c| c.get("component")).and_then(Value::as_str)
            .is_some_and(|kind| matches!(kind, "Text" | "Stat" | "KeyValue" | "Table" | "Progress" | "Callout" | "Chart" | "Tabs" | "Display" | "Keypad" | "TextField"));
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

    fn chart(&self, component: &Value) -> El {
        let kind = component.get("chartType").and_then(Value::as_str).unwrap_or("line").to_lowercase();
        let mut body = col().w_full().min_w(0.0).gap(8.0);
        if let Some(title) = component.get("title") {
            body = body.child(
                text(self.value_text(Some(title)))
                    .font(self.k.ty.small_medium)
                    .color(self.ink()),
            );
        }
        body = match kind.as_str() {
            "bar" => body.child(self.bar_chart(component, false)),
            "column" => body.child(self.bar_chart(component, true)),
            "donut" | "pie" => body.child(self.donut(component)),
            "sparkline" => body.child(self.line_chart(component, true)),
            _ => body.child(self.line_chart(component, false)),
        };
        body
    }

    fn line_chart(&self, component: &Value, sparkline: bool) -> El {
        let height = if sparkline {
            54.0
        } else {
            component.get("height").and_then(Value::as_f64).unwrap_or(170.0).clamp(100.0, 320.0) as f32
        };
        let series = self.chart_series(component);
        if series.is_empty() || series.iter().all(|(_, values, _)| values.is_empty()) {
            return self.fallback("No chart data.");
        }
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        for (_, values, _) in &series {
            for value in values {
                min = min.min(*value);
                max = max.max(*value);
            }
        }
        if !min.is_finite() || !max.is_finite() {
            return self.fallback("No chart data.");
        }
        if (max - min).abs() < 0.001 {
            max = min + 1.0;
        }
        let padding = ((max - min) * 0.08).max(1.0);
        min -= padding;
        max += padding;
        let view_w = 640.0f32;
        let view_h = height;
        let count = series.iter().map(|(_, values, _)| values.len()).max().unwrap_or(0).max(1);
        let x_at = |index: usize| {
            if count <= 1 { view_w / 2.0 } else { view_w * index as f32 / (count - 1) as f32 }
        };
        let y_at = |value: f64| {
            (8.0 + (1.0 - ((value - min) / (max - min))) * (f64::from(view_h) - 16.0)) as f32
        };
        let mut shape = Shape::new();
        if !sparkline {
            for index in 0..=3 {
                let y = view_h * index as f32 / 3.0;
                shape = shape.line([0.0, y], [view_w, y], 1.0, LineCap::Butt, self.k.alpha(self.k.c.border_base, 0.6));
            }
        }
        if sparkline || component.get("chartType").and_then(Value::as_str) == Some("area") {
            if let Some((_, values, color)) = series.first() {
                if values.len() >= 2 {
                    let mut points: Vec<[f32; 2]> = values.iter().enumerate().map(|(index, value)| [x_at(index), y_at(*value)]).collect();
                    points.push([view_w, view_h]);
                    points.push([0.0, view_h]);
                    shape = shape.fill(points, self.k.alpha(*color, 0.16));
                }
            }
        }
        for (_, values, color) in &series {
            if values.len() < 2 {
                continue;
            }
            let points: Vec<[f32; 2]> = values.iter().enumerate().map(|(index, value)| [x_at(index), y_at(*value)]).collect();
            shape = shape.stroke(points, if sparkline { 1.6 } else { 2.2 }, *color);
        }
        shape.view_box = Some([view_w, view_h]);
        let mut body = col().w_full().min_w(0.0).gap(5.0).child(canvas(shape).w_full().min_w(0.0).h(height));
        if !sparkline {
            let labels = self.chart_labels(component);
            if !labels.is_empty() {
                body = body.child(self.chart_label_row(labels));
            }
            if series.len() > 1 {
                body = body.child(self.chart_legend(&series));
            }
        }
        body
    }

    fn bar_chart(&self, component: &Value, vertical: bool) -> El {
        let items = self.chart_items(component);
        if items.is_empty() {
            return self.fallback("No chart data.");
        }
        let max = component.get("max").and_then(Value::as_f64)
            .unwrap_or_else(|| items.iter().map(|(_, value, _)| *value).fold(0.0, f64::max))
            .max(1.0);
        if vertical {
            let mut bars = row().w_full().min_w(0.0).h(150.0).gap(8.0).items_end();
            let mut labels = row().w_full().min_w(0.0).gap(8.0);
            for (index, (label, value, color)) in items.iter().take(12).enumerate() {
                let fraction = (*value / max).clamp(0.0, 1.0) as f32;
                bars = bars.child(
                    col().grow(1.0).h_full().min_w(0.0).justify_end().items_center()
                        .child(el().w_full().h_frac(fraction).min_h(2.0).radius(4.0).fill(*color)),
                );
                labels = labels.child(
                    col().grow(1.0).min_w(0.0).items_center().gap(1.0)
                        .child(text(self.short(label, 14)).font(self.k.ty.text_xsmall).color(self.soft()).truncate_middle())
                        .child(text(format_number(*value)).font(self.k.ty.text_xsmall).color(self.dim()))
                        .key(format!("ui-chart-label-{}-{index}", self.surface_id)),
                );
            }
            return col().w_full().min_w(0.0).gap(6.0).child(bars).child(labels);
        }

        let mut list = col().w_full().min_w(0.0).gap(7.0);
        for (index, (label, value, color)) in items.iter().take(20).enumerate() {
            let fraction = (*value / max).clamp(0.0, 1.0) as f32;
            list = list.child(
                row().w_full().min_w(0.0).gap(8.0).items_center()
                    .child(text(self.short(label, 22)).font(self.k.ty.small).color(self.soft()).w(128.0).truncate_middle())
                    .child(
                        row().grow(1.0).min_w(0.0).h(10.0).radius(5.0).fill(self.k.c.layer_03)
                            .child(el().w_frac(fraction).h_full().radius(5.0).fill(*color)),
                    )
                    .child(
                        col().w(56.0).items_end().child(
                            text(format_number(*value)).font(self.k.ty.text_xsmall).color(self.ink()),
                        ),
                    )
                    .key(format!("ui-chart-bar-{}-{index}", self.surface_id)),
            );
        }
        list
    }

    fn donut(&self, component: &Value) -> El {
        let items = self.chart_items(component);
        let total: f64 = items.iter().map(|(_, value, _)| (*value).max(0.0)).sum();
        if items.is_empty() || total <= 0.0 {
            return self.fallback("No chart data.");
        }
        let size = 148.0f32;
        let center = size / 2.0;
        let radius = 56.0f32;
        let thickness = 18.0f32;
        let top = center - radius;
        let bottom = center + radius;
        let full = format!("M {center} {top} A {radius} {radius} 0 1 1 {center} {bottom} A {radius} {radius} 0 1 1 {center} {top}");
        let mut shape = Shape::new()
            .stroke_svg(&full, thickness, LineCap::Butt, self.k.alpha(self.k.c.border_base, 0.55));
        if items.len() == 1 {
            shape = shape.stroke_svg(&full, thickness, LineCap::Round, items[0].2);
        } else {
            let mut angle = -std::f32::consts::FRAC_PI_2;
            for (_, value, color) in items.iter().take(12) {
                let fraction = (*value / total).clamp(0.0, 1.0) as f32;
                if fraction <= 0.0 {
                    continue;
                }
                if fraction >= 0.999 {
                    shape = shape.stroke_svg(&full, thickness, LineCap::Round, *color);
                    angle = -std::f32::consts::FRAC_PI_2;
                    continue;
                }
                let sweep = fraction * std::f32::consts::TAU;
                let end = angle + sweep;
                let x0 = center + radius * angle.cos();
                let y0 = center + radius * angle.sin();
                let x1 = center + radius * end.cos();
                let y1 = center + radius * end.sin();
                let large = if sweep > std::f32::consts::PI { 1 } else { 0 };
                let path = format!("M {x0} {y0} A {radius} {radius} 0 {large} 1 {x1} {y1}");
                shape = shape.stroke_svg(&path, thickness, LineCap::Round, *color);
                angle = end;
            }
        }
        let center_value = component.get("centerValue").map(|value| self.value_text(Some(value)))
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| format_number(total));
        let center_label = component.get("centerLabel").map(|value| self.value_text(Some(value)))
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "total".into());
        let ring = el().size(size, size)
            .child(canvas(shape).absolute(0.0, 0.0).size(size, size))
            .child(
                col().absolute(0.0, 0.0).size(size, size).items_center().justify_center().gap(1.0)
                    .child(text(center_value).font(TextStyle::new(22.0, 650.0)).color(self.ink()))
                    .child(text(center_label).font(self.k.ty.text_xsmall).color(self.dim())),
            );

        let mut legend = col().grow(1.0).min_w(0.0).gap(7.0);
        for (label, value, color) in items.iter().take(12) {
            let percent = (*value / total * 100.0).round();
            legend = legend.child(
                row().w_full().min_w(0.0).gap(7.0).items_center()
                    .child(el().size(7.0, 7.0).radius(4.0).fill(*color))
                    .child(text(self.short(label, 28)).font(self.k.ty.small).color(self.ink()).grow(1.0).min_w(0.0).truncate_middle())
                    .child(text(format!("{percent}%")).font(self.k.ty.text_xsmall).color(self.soft())),
            );
        }
        row().w_full().min_w(0.0).gap(16.0).items_center().child(ring).child(legend)
    }

    fn tabs(&self, id: &str, component: &Value, depth: usize) -> El {
        let items = self.resolve(component.get("items")).and_then(Value::as_array).cloned().unwrap_or_default();
        let key = format!("{}:{}", self.surface_id, id);
        let mut current = self.state.surface_tabs.get(&key).cloned().unwrap_or_default();
        if current.is_empty() {
            current = self.value_text(component.get("value"));
        }
        if current.is_empty() {
            if let Some(first) = items.first() {
                current = self.value_text(first.get("value"));
                if current.is_empty() {
                    current = self.value_text(first.get("label"));
                }
            }
        }
        let action = self.action_for(id, component);
        let mut group = row().w_full().min_w(0.0).gap(4.0).items_center();
        let mut selected_panel: Option<String> = None;
        for (index, item) in items.iter().take(12).enumerate() {
            let label = self.value_text(item.get("label"));
            let mut value_text = self.value_text(item.get("value"));
            if value_text.is_empty() {
                value_text = label.clone();
            }
            let selected = value_text == current;
            let panel = item.get("child").and_then(Value::as_str).map(str::to_owned);
            if selected {
                selected_panel = panel.clone();
            }
            let mut button = Button::new(label.clone())
                .control_size(ControlSize::Small)
                .variant(if selected { ButtonVariant::Contrast } else { ButtonVariant::Outline });
            let tab_key = key.clone();
            let tab_value = value_text.clone();
            let tab_label = label.clone();
            let tab_action = if panel.is_some() { None } else { action.clone() };
            button = button.on_press(move |s: &mut State| {
                s.surface_tabs.insert(tab_key.clone(), tab_value.clone());
                s.status = format!("Showing {tab_label}");
                if let Some(action) = tab_action.clone() {
                    send_ui_action(s, action);
                }
            });
            group = group.child(button.build(self.k).key(format!("ui-tab-{}-{id}-{index}", self.surface_id)));
        }
        let mut body = col().w_full().min_w(0.0).gap(8.0);
        if let Some(title) = component.get("title") {
            body = body.child(text(self.value_text(Some(title))).font(self.label_font()).color(self.dim()));
        }
        body = body.child(group);
        if let Some(panel) = selected_panel {
            body = body.child(self.component(&panel, depth + 1));
        }
        body
    }

    fn chart_series(&self, component: &Value) -> Vec<(String, Vec<f64>, Color)> {
        let default_color = component.get("tone").and_then(Value::as_str)
            .map(|tone| self.tone_color(tone))
            .unwrap_or_else(|| self.accent());
        if let Some(series) = self.resolve(component.get("series")).and_then(Value::as_array) {
            let mut out = Vec::new();
            for (index, item) in series.iter().take(6).enumerate() {
                let values = self.resolve(item.get("values")).and_then(Value::as_array)
                    .map(|values| values.iter().filter_map(value_number).collect::<Vec<_>>())
                    .unwrap_or_default();
                if values.is_empty() {
                    continue;
                }
                let label = item.get("label").map(|value| self.value_text(Some(value)))
                    .filter(|label| !label.is_empty())
                    .unwrap_or_else(|| format!("Series {}", index + 1));
                let color = item.get("tone").and_then(Value::as_str)
                    .map(|tone| self.tone_color(tone))
                    .unwrap_or(default_color);
                out.push((label, values, color));
            }
            if !out.is_empty() {
                return out;
            }
        }
        let items = self.chart_items(component);
        if !items.is_empty() {
            return vec![(
                component.get("title").map(|value| self.value_text(Some(value))).unwrap_or_else(|| "Series".into()),
                items.iter().map(|(_, value, _)| *value).collect(),
                default_color,
            )];
        }
        let values = self.chart_values(component);
        vec![("Series".into(), values, default_color)]
    }

    fn chart_items(&self, component: &Value) -> Vec<(String, f64, Color)> {
        let default_color = component.get("tone").and_then(Value::as_str)
            .map(|tone| self.tone_color(tone))
            .unwrap_or_else(|| self.accent());
        let mut items: Vec<(String, f64, Color)> = self.resolve(component.get("items")).and_then(Value::as_array)
            .map(|items| items.iter().take(32).enumerate().filter_map(|(index, item)| {
                let value = item.get("value").and_then(value_number)?;
                let label = item.get("label").map(|label| self.value_text(Some(label)))
                    .filter(|label| !label.is_empty())
                    .unwrap_or_else(|| format!("Item {}", index + 1));
                let color = item.get("tone").and_then(Value::as_str)
                    .map(|tone| self.tone_color(tone))
                    .unwrap_or(default_color);
                Some((label, value, color))
            }).collect())
            .unwrap_or_default();
        if items.is_empty() {
            let labels = self.chart_labels(component);
            items = self.chart_values(component).iter().enumerate().map(|(index, value)| {
                (labels.get(index).cloned().unwrap_or_else(|| format!("Item {}", index + 1)), *value, default_color)
            }).collect();
        }
        items
    }

    fn chart_values(&self, component: &Value) -> Vec<f64> {
        self.resolve(component.get("values")).and_then(Value::as_array)
            .map(|values| values.iter().filter_map(value_number).collect())
            .unwrap_or_default()
    }

    fn chart_labels(&self, component: &Value) -> Vec<String> {
        self.resolve(component.get("labels")).and_then(Value::as_array)
            .map(|labels| labels.iter().take(32).map(|label| self.value_text(Some(label))).collect())
            .unwrap_or_default()
    }

    fn chart_label_row(&self, labels: Vec<String>) -> El {
        let step = ((labels.len() as f32 / 8.0).ceil() as usize).max(1);
        let mut row = row().w_full().min_w(0.0).gap(4.0);
        for (index, label) in labels.iter().enumerate() {
            if index % step != 0 && index + 1 != labels.len() {
                continue;
            }
            row = row.child(
                col().grow(1.0).min_w(0.0).items_center()
                    .child(text(self.short(label, 16)).font(self.k.ty.text_xsmall).color(self.dim()).truncate_middle()),
            );
        }
        row
    }

    fn chart_legend(&self, series: &[(String, Vec<f64>, Color)]) -> El {
        let mut legend = row().w_full().min_w(0.0).gap(12.0).items_center();
        for (label, _, color) in series.iter().take(6) {
            legend = legend.child(
                row().gap(4.0).items_center()
                    .child(el().size(6.0, 6.0).radius(3.0).fill(*color))
                    .child(text(label.clone()).font(self.k.ty.text_xsmall).color(self.soft())),
            );
        }
        legend
    }

    fn tone_color(&self, tone: &str) -> Color {
        match tone {
            "success" => self.k.c.success.fg,
            "warn" => self.k.c.warning.fg,
            "danger" => self.k.c.danger.fg,
            "info" => self.k.c.info.fg,
            _ => self.accent(),
        }
    }

    fn short(&self, value: &str, max: usize) -> String {
        let mut out: String = value.chars().take(max).collect();
        if value.chars().count() > max {
            out.push('…');
        }
        out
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

    fn display(&self, id: &str, component: &Value) -> El {
        let key = self.value_key(id, component);
        let display_value = self.local_value(&key)
            .or_else(|| {
                let value = self.value_text(component.get("value"));
                (!value.is_empty()).then_some(value)
            })
            .unwrap_or_default();
        let placeholder = self.value_text(component.get("placeholder"));
        let label = self.value_text(component.get("label"));
        let prefix = self.value_text(component.get("prefix"));
        let (bg, fg, border) = component.get("tone").and_then(Value::as_str)
            .map(|tone| self.tone(tone))
            .unwrap_or((self.k.c.layer_03, self.ink(), self.k.c.border_base));
        let empty = display_value.is_empty();
        let shown = if empty { placeholder } else { display_value };
        let mut panel = col()
            .w_full()
            .min_w(0.0)
            .gap(3.0)
            .padding(10.0)
            .radius(8.0)
            .fill(bg)
            .border(1.0, border);
        if !label.is_empty() {
            panel = panel.child(text(label).font(self.label_font()).color(self.dim()));
        }
        let mut line = row().w_full().min_w(0.0).gap(6.0).items_center();
        if !prefix.is_empty() {
            line = line.child(text(prefix).font(self.k.ty.body).color(self.soft()));
        }
        line = line.child(
            text(shown)
                .font(TextStyle { size: 24.0, line_height: 30.0, ..self.k.ty.mono })
                .color(if empty { self.dim() } else { fg })
                .w_full()
                .min_w(0.0)
                .wrap(),
        );
        panel.child(line)
    }

    fn keypad(&self, id: &str, component: &Value) -> El {
        let key = self.value_key(id, component);
        let initial = self.local_value(&key)
            .or_else(|| {
                let value = self.value_text(component.get("value"));
                (!value.is_empty()).then_some(value)
            })
            .unwrap_or_default();
        let mode = component.get("mode").and_then(Value::as_str).unwrap_or("number").to_owned();
        let action = self.action_for(id, component);
        let rows = self.keypad_rows(component, &mode);
        let mut grid = col().w_full().min_w(0.0).gap(6.0);
        for (row_index, keys) in rows.iter().enumerate() {
            let mut line = row().w_full().min_w(0.0).gap(6.0).items_center();
            for (column_index, (label, value)) in keys.iter().enumerate() {
                let value_key = value.clone();
                let slot = key.clone();
                let initial = initial.clone();
                let mode = mode.clone();
                let action = action.clone();
                let variant = if matches!(value.as_str(), "=" | "Enter" | "enter" | "Submit" | "submit") {
                    ButtonVariant::Contrast
                } else if matches!(value.as_str(), "C" | "Backspace" | "⌫") {
                    ButtonVariant::Ghost
                } else {
                    ButtonVariant::Outline
                };
                let button = Button::new(label.clone())
                    .control_size(ControlSize::Small)
                    .variant(variant)
                    .on_press(move |s: &mut State| {
                        let current = s.surface_values.get(&slot).cloned().unwrap_or_else(|| initial.clone());
                        let next = keypad_next(&mode, &value_key, &current);
                        s.surface_values.insert(slot.clone(), next.clone());
                        if matches!(value_key.as_str(), "Enter" | "enter" | "Submit" | "submit") {
                            if let Some(action) = action.clone() {
                                let mut action = action;
                                if action.get("context").is_some_and(Value::is_object) {
                                    action["context"]["value"] = json!(next);
                                }
                                send_ui_action(s, action);
                            }
                        }
                    })
                    .build(self.k)
                    .w_full()
                    .key(format!("ui-key-{}-{id}-{row_index}-{column_index}", self.surface_id));
                line = line.child(col().grow(1.0).min_w(0.0).child(button));
            }
            grid = grid.child(line);
        }
        let mut body = col().w_full().min_w(0.0).gap(6.0);
        let title = self.value_text(component.get("title"));
        if !title.is_empty() {
            body = body.child(text(title).font(self.k.ty.small_medium).color(self.ink()));
        }
        let label = self.value_text(component.get("label"));
        if !label.is_empty() {
            body = body.child(text(label).font(self.label_font()).color(self.dim()));
        }
        body.child(grid)
    }

    fn keypad_rows(&self, component: &Value, mode: &str) -> Vec<Vec<(String, String)>> {
        let custom = self.resolve(component.get("keys")).and_then(Value::as_array);
        if let Some(keys) = custom {
            let columns = component.get("columns").and_then(Value::as_u64).unwrap_or(4).clamp(1, 8) as usize;
            let pairs: Vec<(String, String)> = keys.iter().map(|item| {
                let label = self.value_text(item.get("label"));
                let value = item.get("value").map(|value| self.value_text(Some(value))).unwrap_or_else(|| label.clone());
                (label, if value.is_empty() { "".into() } else { value })
            }).collect();
            let mut rows = Vec::new();
            for chunk in pairs.chunks(columns) {
                rows.push(chunk.to_vec());
            }
            return rows;
        }
        let pair = |label: &str, value: &str| (label.to_owned(), value.to_owned());
        match mode {
            "calculator" => vec![
                vec![pair("7", "7"), pair("8", "8"), pair("9", "9"), pair("÷", "/")],
                vec![pair("4", "4"), pair("5", "5"), pair("6", "6"), pair("×", "*")],
                vec![pair("1", "1"), pair("2", "2"), pair("3", "3"), pair("−", "-")],
                vec![pair("0", "0"), pair(".", "."), pair("=", "="), pair("+", "+")],
                vec![pair("C", "C"), pair("⌫", "Backspace")],
            ],
            "letters" => vec![
                vec![pair("Q", "q"), pair("W", "w"), pair("E", "e"), pair("R", "r"), pair("T", "t")],
                vec![pair("Y", "y"), pair("U", "u"), pair("I", "i"), pair("O", "o"), pair("P", "p")],
                vec![pair("A", "a"), pair("S", "s"), pair("D", "d"), pair("F", "f"), pair("G", "g")],
                vec![pair("H", "h"), pair("J", "j"), pair("K", "k"), pair("L", "l"), pair("⌫", "Backspace")],
                vec![pair("Z", "z"), pair("X", "x"), pair("C", "c"), pair("V", "v"), pair("B", "b")],
                vec![pair("N", "n"), pair("M", "m"), pair("Space", "Space"), pair("Clear", "C"), pair("Enter", "Enter")],
            ],
            "direction" => vec![
                vec![pair("↑", "up")],
                vec![pair("←", "left"), pair("↓", "down"), pair("→", "right")],
                vec![pair("Enter", "Enter"), pair("Clear", "C")],
            ],
            _ => vec![
                vec![pair("7", "7"), pair("8", "8"), pair("9", "9"), pair("⌫", "Backspace")],
                vec![pair("4", "4"), pair("5", "5"), pair("6", "6"), pair("C", "C")],
                vec![pair("1", "1"), pair("2", "2"), pair("3", "3"), pair(".", ".")],
                vec![pair("0", "0"), pair("Enter", "Enter")],
            ],
        }
    }

    fn slider(&self, id: &str, component: &Value) -> El {
        let local_key = self.value_key(id, component);
        let value = self.local_value(&local_key)
            .and_then(|value| value.parse::<f32>().ok())
            .unwrap_or_else(|| self.number(component.get("value")).unwrap_or(0.0) as f32);
        let min = self.number(component.get("min")).unwrap_or(0.0) as f32;
        let max = self.number(component.get("max")).unwrap_or(100.0) as f32;
        let step = self.number(component.get("step")).unwrap_or(1.0) as f32;
        let label = self.value_text(component.get("label"));
        let action = self.action_for(id, component);
        Slider::new(format!("{}:{}:{}", self.surface_id, id, self.revision), value)
            .range(min..=max)
            .step(step)
            .label(label)
            .on_change(move |s: &mut State, value: f32, done: bool| {
                s.surface_values.insert(local_key.clone(), format_number(f64::from(value)));
                if !done {
                    return;
                }
                if let Some(action) = action.clone() {
                    let mut action = action;
                    if action.get("context").is_some_and(Value::is_object) {
                        action["context"]["value"] = json!(value);
                    }
                    send_ui_action(s, action);
                }
            })
            .build(self.k)
    }

    fn value_key(&self, id: &str, component: &Value) -> String {
        if let Some(path) = component.get("value").and_then(|value| value.get("@path")).and_then(Value::as_str) {
            format!("{}:{}", self.surface_id, path)
        } else {
            format!("{}:{}", self.surface_id, id)
        }
    }

    fn local_value(&self, key: &str) -> Option<String> {
        self.state.surface_values.get(key).cloned()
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

fn keypad_next(mode: &str, key: &str, current: &str) -> String {
    match key {
        "C" | "clear" => String::new(),
        "Backspace" | "⌫" => {
            let mut chars: Vec<char> = current.chars().collect();
            chars.pop();
            chars.into_iter().collect()
        }
        "Space" => format!("{current} "),
        "Enter" | "enter" | "Submit" | "submit" => current.to_owned(),
        "=" if mode == "calculator" => eval_expression(current).map(format_number).unwrap_or_else(|| "Error".into()),
        _ if mode == "direction" => key.to_owned(),
        _ if current == "Error" => key.to_owned(),
        _ => format!("{current}{key}"),
    }
}

fn eval_expression(input: &str) -> Option<f64> {
    let normalized = input.replace('×', "*").replace('÷', "/").replace('−', "-");
    let mut parser = ExprParser { bytes: normalized.as_bytes(), pos: 0 };
    let value = parser.expression()?;
    parser.skip();
    (parser.pos == parser.bytes.len()).then_some(value)
}

struct ExprParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> ExprParser<'a> {
    fn skip(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip();
        self.bytes.get(self.pos).copied()
    }

    fn expression(&mut self) -> Option<f64> {
        let mut value = self.term()?;
        loop {
            match self.peek() {
                Some(b'+') => {
                    self.pos += 1;
                    value += self.term()?;
                }
                Some(b'-') => {
                    self.pos += 1;
                    value -= self.term()?;
                }
                _ => break,
            }
        }
        Some(value)
    }

    fn term(&mut self) -> Option<f64> {
        let mut value = self.factor()?;
        loop {
            match self.peek() {
                Some(b'*') => {
                    self.pos += 1;
                    value *= self.factor()?;
                }
                Some(b'/') => {
                    self.pos += 1;
                    let divisor = self.factor()?;
                    if divisor == 0.0 {
                        return None;
                    }
                    value /= divisor;
                }
                _ => break,
            }
        }
        Some(value)
    }

    fn factor(&mut self) -> Option<f64> {
        match self.peek()? {
            b'-' => {
                self.pos += 1;
                Some(-self.factor()?)
            }
            b'+' => {
                self.pos += 1;
                self.factor()
            }
            b'(' => {
                self.pos += 1;
                let value = self.expression()?;
                if self.peek()? != b')' {
                    return None;
                }
                self.pos += 1;
                Some(value)
            }
            _ => self.number(),
        }
    }

    fn number(&mut self) -> Option<f64> {
        self.skip();
        let start = self.pos;
        while let Some(byte) = self.bytes.get(self.pos) {
            if byte.is_ascii_digit() || *byte == b'.' {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return None;
        }
        std::str::from_utf8(&self.bytes[start..self.pos]).ok()?.parse().ok()
    }
}

fn value_number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| {
        value.as_str().and_then(|text| text.trim().trim_end_matches('%').parse().ok())
    })
}

fn format_number(value: f64) -> String {
    if (value - value.round()).abs() < 0.005 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.1}")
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
