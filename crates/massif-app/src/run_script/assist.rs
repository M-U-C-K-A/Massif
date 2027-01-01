use super::*;
use std::ops::Range;

#[derive(Default)]
pub(super) struct Assist {
    builder: Option<Variable>,
    selection: Option<Range<usize>>,
    completion: Option<Completion>,
}

struct Variable {
    name: String,
    label: String,
    kind: &'static str,
    pick: &'static str,
    comparison: &'static str,
    low: f64,
    high: f64,
    number: f64,
    flag: bool,
    species: String,
    text: String,
    replace: Option<Range<usize>>,
}

impl Variable {
    fn new(source: &str, selection: Option<Range<usize>>) -> Self {
        let picked = selection
            .as_ref()
            .and_then(|r| source.get(r.clone()))
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| v.is_finite());
        let number = picked.unwrap_or(0.5);
        Self {
            name: String::new(),
            label: String::new(),
            kind: "float",
            pick: "",
            comparison: ">=",
            low: number.min(0.0),
            high: number.max(1.0),
            number,
            flag: false,
            species: "oak".into(),
            text: String::new(),
            replace: picked.and(selection),
        }
    }

    fn header(&self, source: &str) -> Result<String, &'static str> {
        let name = self.name.trim();
        if name.is_empty()
            || name.starts_with(|c: char| c.is_ascii_digit())
            || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            || "and break do else elseif end false for function if in local nil not or repeat return then true until while"
                .split_whitespace()
                .any(|k| k == name)
        {
            return Err("Use a Lua identifier such as strength or snow_line.");
        }
        if Descriptor::parse(source).params.iter().any(|p| p.name == name) {
            return Err("This variable already exists.");
        }
        let key = format!("-- script.param.{name}");
        let mut lines = format!("{key}.type={}\n", self.kind);
        if !self.label.trim().is_empty() {
            lines.push_str(&format!("{key}.displayName={}\n", self.label.trim()));
        }
        let default = match self.kind {
            "float" | "integer" => {
                if self.low >= self.high || !(self.high - self.low).is_finite() || !(self.low..=self.high).contains(&self.number) {
                    return Err("Choose a minimum below the maximum and a default inside the range.");
                }
                lines.push_str(&format!("{key}.min={}\n{key}.max={}\n", self.low, self.high));
                if self.pick.is_empty() && matches!(name, "height" | "y" | "slope") {
                    lines.push_str(&format!("{key}.pick=off\n"));
                } else if !self.pick.is_empty() {
                    lines.push_str(&format!("{key}.pick={}{}\n", self.pick, self.comparison));
                }
                self.number.to_string()
            }
            "layers" => return Ok(lines),
            "species" => self.species.clone(),
            "boolean" => self.flag.to_string(),
            _ => self.text.clone(),
        };
        Ok(format!("{lines}{key}.default={default}\n"))
    }

    fn ui(&mut self, ui: &mut Ui, source: &mut String) -> bool {
        let mut close = false;
        well(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut self.name).hint_text("strength").desired_width(125.));
                ui.label("Label");
                ui.add(egui::TextEdit::singleline(&mut self.label).hint_text("Strength").desired_width(140.));
            });
            ui.horizontal_wrapped(|ui| {
                for (kind, title) in [("float", "Slider"), ("integer", "Whole number"), ("boolean", "Toggle"), ("string", "Text"), ("species", "Tree species"), ("layers", "Layers")] {
                    if ui.selectable_value(&mut self.kind, kind, title).changed() && kind == "integer" {
                        self.low = self.low.floor();
                        self.high = self.high.ceil();
                        self.number = self.number.round();
                    }
                }
            });
            ui.horizontal_wrapped(|ui| match self.kind {
                "float" | "integer" => {
                    let integer = self.kind == "integer";
                    for (label, v) in [("Min", &mut self.low), ("Max", &mut self.high), ("Default", &mut self.number)] {
                        ui.label(label);
                        ui.add(
                            egui::DragValue::new(v)
                                .speed(if integer { 1. } else { 0.01 })
                                .max_decimals(if integer { 0 } else { 4 }),
                        );
                    }
                }
                "layers" => { ui.weak("Choose one or more map layers before Preview. Each has a kind, id and name."); }
                "species" => {
                    ui.label("Default");
                    if let Some(key) = crate::species_ui::script_picker(ui, "script species default", &self.species) {
                        self.species = key;
                    }
                }
                "boolean" => {
                    ui.checkbox(&mut self.flag, "On by default");
                }
                _ => {
                    ui.label("Default");
                    ui.text_edit_singleline(&mut self.text);
                }
            });
            if matches!(self.kind, "float" | "integer") {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Map input");
                    for (field, label) in [("", "Off"), ("height", "Height"), ("relative_height", "Above sea"), ("slope", "Slope °")] {
                        if ui.selectable_value(&mut self.pick, field, label).changed() && !field.is_empty() {
                            let (min, max) = if field == "slope" { (0., 90.) } else { (-512., 1024.) };
                            self.low = min;
                            self.high = max;
                            self.number = self.number.clamp(min, max);
                        }
                    }
                    if !self.pick.is_empty() {
                        ui.separator();
                        for op in ["<", "<=", "=", ">=", ">"] {
                            ui.selectable_value(&mut self.comparison, op, op);
                        }
                    }
                });
            }
            if matches!(self.kind, "float" | "integer")
                && self.low < self.high
                && (self.high - self.low).is_finite()
                && (self.low..=self.high).contains(&self.number)
            {
                ui.add(
                    Field::new(&mut self.number, self.low..=self.high)
                        .max_decimals(if self.kind == "integer" { 0 } else { 4 })
                        .width(240.),
                );
            }
            let header = self.header(source);
            if let Err(message) = header {
                ui.weak(message);
            } else if self.replace.is_some() {
                ui.label(format!("Replace the selected number with massif.params.{}", self.name.trim()));
            } else {
                ui.label(format!("Use massif.params.{} in the code, then save.", self.name.trim()));
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(header.is_ok(), egui::Button::new("Insert variable")).clicked() {
                    if let Some(range) = &self.replace {
                        source.replace_range(range.clone(), &format!("massif.params.{}", self.name.trim()));
                    }
                    source.insert_str(0, &header.unwrap());
                    close = true;
                }
                close |= ui.button("Cancel").clicked();
            });
        });
        close
    }
}

struct Completion {
    id: egui::Id,
    range: Range<usize>,
    choices: Vec<String>,
}

fn candidates(source: &str, pos: usize) -> (Range<usize>, Vec<String>) {
    let line = source[..pos].rsplit('\n').next().unwrap();
    let prefix = line
        .rsplit(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '.' | ':'))
        .next()
        .unwrap();
    let range = pos - prefix.len()..pos;
    if prefix.len() < 2 || line.contains("--") {
        return (range, vec![]);
    }
    let mut choices = Vec::new();
    if line[..line.len() - prefix.len()].trim().trim_end_matches('=').trim() == "preview_color" {
        for &(name, _) in massif_script::overlay::COLORS {
            if name.starts_with(prefix) && name != prefix {
                choices.push(name.to_owned());
            }
        }
    }
    for p in Descriptor::parse(source).params {
        for base in ["massif.params.", "params.", "p."] {
            let item = format!("{base}{}", p.name);
            if (item.starts_with(prefix) || (base == "massif.params." && p.name.starts_with(prefix))) && item != prefix {
                choices.push(item);
            }
        }
    }
    for item in [
        "preview_color = BLUE",
        "preview_color = nil",
        "massif.map",
        "massif.params",
        "massif.map:tree_layer(",
        "map:tree_layer(",
        "massif.map:tiles()",
        "massif.map:bounds()",
        "massif.map:get(",
        "massif.map:set(",
        "massif.map:terrain_id(",
        "massif.map.sea_level",
        "map:tiles()",
        "map:bounds()",
        "map:get(",
        "map:set(",
        "map:terrain_id(",
        "map.sea_level",
        "math.clamp(",
        "math.floor(",
        "math.abs(",
        "math.min(",
        "math.max(",
        "print(",
        "local ",
        "function ",
        "return ",
        "true",
        "false",
        "then",
        "end",
    ] {
        if item.starts_with(prefix) && item != prefix {
            choices.push(item.to_owned());
        }
    }
    choices.sort_by_key(|s| s.len());
    (range, choices)
}

impl Completion {
    fn apply(&self, ui: &Ui, source: &mut String, index: usize) {
        let item = &self.choices[index];
        source.replace_range(self.range.clone(), item);
        let cursor = egui::text::CCursor::new(source[..self.range.start + item.len()].chars().count());
        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), self.id) {
            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(cursor)));
            state.store(ui.ctx(), self.id);
        }
        ui.memory_mut(|m| m.request_focus(self.id));
    }
}

impl Assist {
    pub fn button(&mut self, ui: &mut Ui, source: &str) {
        if ui
            .button("+ Variable")
            .on_hover_text("Select a number in the code first to replace it with a variable.")
            .clicked()
        {
            self.builder = Some(Variable::new(source, self.selection.clone()));
            self.completion = None;
        }
    }

    pub fn form(&mut self, ui: &mut Ui, source: &mut String) {
        if let Some(builder) = &mut self.builder
            && builder.ui(ui, source)
        {
            self.builder = None;
            self.selection = None;
        }
    }

    pub fn before_edit(&mut self, ui: &mut Ui, id: egui::Id, source: &mut String) {
        if self.builder.is_some() {
            ui.disable();
        }
        if ui.is_enabled()
            && self.completion.is_some()
            && ui.memory(|m| m.has_focus(id))
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab))
        {
            self.completion.take().unwrap().apply(ui, source, 0);
        }
    }

    pub fn after_edit(&mut self, ui: &Ui, id: egui::Id, source: &str, output: egui::text_edit::TextEditOutput) {
        if !ui.is_enabled() {
            self.completion = None;
            return;
        }
        if !output.response.has_focus() {
            return;
        }
        self.completion = None;
        self.selection = None;
        let Some(cursor) = output.cursor_range else {
            return;
        };
        let range = cursor.as_sorted_char_range();
        let byte = |i: usize| source.char_indices().nth(i).map_or(source.len(), |(b, _)| b);
        let pos = byte(range.start.0);
        if !cursor.is_empty() {
            self.selection = Some(pos..byte(range.end.0));
            return;
        }
        if source[pos..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
            return;
        }
        let (range, choices) = candidates(source, pos);
        if !choices.is_empty() {
            self.completion = Some(Completion { id, range, choices });
        }
    }

    pub fn suggestions(&mut self, ui: &mut Ui, source: &mut String) {
        let Some(c) = &self.completion else {
            return;
        };
        let mut chosen = None;
        ui.horizontal(|ui| {
            ui.weak("Tab");
            for (i, item) in c.choices.iter().enumerate() {
                if ui.small_button(item).clicked() {
                    chosen = Some(i);
                }
            }
        });
        if let Some(i) = chosen {
            c.apply(ui, source, i);
            self.completion = None;
        } else if !ui.memory(|m| m.has_focus(c.id)) && !ui.input(|i| i.pointer.any_down()) {
            self.completion = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::{Harness, kittest::Queryable};

    #[test]
    fn scripts_page_variable_replaces_selected_value() {
        let source = "local amount = 0.5".to_string();
        let mut v = Variable::new(&source, Some(15..18));
        v.name = "strength".into();
        v.label = "Blend strength".into();
        let mut h = Harness::builder()
            .with_size(egui::vec2(580., 320.))
            .with_accessibility_check(false)
            .build_ui_state(
                |ui, (v, source): &mut (Variable, String)| {
                    v.ui(ui, source);
                },
                (v, source),
            );
        h.run_steps(3);
        h.get_by_label("Insert variable").click();
        h.run_steps(2);
        let (v, source) = h.state();
        assert!(source.ends_with("local amount = massif.params.strength"));
        let d = Descriptor::parse(source);
        assert_eq!(d.params[0].bounds(), Some((0., 1.)));
        assert_eq!(d.params[0].label(), "Blend strength");
        assert_eq!(d.defaults()[0].1, ParamValue::Float(0.5));
        assert!(v.header(source).is_err());
    }

    #[test]
    fn scripts_page_tab_completion() {
        let mut h = Harness::builder()
            .with_size(egui::vec2(580., 320.))
            .with_accessibility_check(false)
            .build_ui_state(
                |ui, (assist, source): &mut (Assist, String)| {
                    let id = ui.make_persistent_id("lua");
                    assist.before_edit(ui, id, source);
                    let out = egui::TextEdit::multiline(source).code_editor().id(id).show(ui);
                    assist.after_edit(ui, id, source, out);
                    assist.suggestions(ui, source);
                },
                (Assist::default(), String::new()),
            );
        h.run_steps(2);
        let role = egui::accesskit::Role::MultilineTextInput;
        h.get_by_role(role).click();
        h.run_steps(2);
        h.get_by_role(role).type_text("local m = massif.ma");
        h.run_steps(2);
        h.key_press(egui::Key::Tab);
        h.run_steps(2);
        assert_eq!(h.state().1, "local m = massif.map");
        let s = "-- script.param.strength.type=float\nprint('é', massif.params.str";
        let (range, options) = candidates(s, s.len());
        assert_eq!(&s[range], "massif.params.str");
        assert_eq!(options, ["massif.params.strength"]);
    }
}
