use egui::{Align, Color32, Layout, RichText, Role, Stroke, Ui, vec2};

use super::IdePalette;
use crate::{accessibility, theme};

pub(super) const ROW: f32 = 28.0;

pub(super) fn label(ui: &mut Ui, p: &IdePalette, text: &str, width: f32) {
    ui.allocate_ui_with_layout(vec2(width, ROW), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_width(width);
        ui.add(egui::Label::new(RichText::new(text).font(theme::regular(13.0)).color(p.text)).extend());
    });
}

pub(super) fn framed<R>(ui: &mut Ui, p: &IdePalette, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        for state in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active, &mut widgets.open] {
            state.bg_fill = p.text_field;
            state.weak_bg_fill = p.text_field;
            state.bg_stroke = Stroke::new(1.0, p.text_field_border);
            state.fg_stroke.color = p.text;
            state.expansion = 0.0;
        }
        widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
        widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
        widgets.open.bg_stroke = Stroke::new(1.0, p.accent);
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.text_field_border);
        add(ui)
    })
    .inner
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pointer {
    Away,
    Over,
    Down,
}

fn pointer(ui: &Ui, live: bool) -> Pointer {
    let Some(response) = ui.ctx().read_response(ui.next_auto_id()).filter(|_| live && ui.is_enabled()) else {
        return Pointer::Away;
    };
    if response.is_pointer_button_down_on() {
        Pointer::Down
    } else if response.hovered() {
        Pointer::Over
    } else {
        Pointer::Away
    }
}

pub(super) trait Answered {
    fn answered(&self) -> &egui::Response;
}

impl Answered for egui::Response {
    fn answered(&self) -> &egui::Response {
        self
    }
}

impl Answered for egui::WidgetAtomResponse {
    fn answered(&self) -> &egui::Response {
        &self.response
    }
}

const FOCUS_RING_GAP: f32 = 2.0;

fn focus_ring(ui: &Ui, p: &IdePalette, response: &egui::Response) {
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect.expand(FOCUS_RING_GAP),
            8,
            Stroke::new(1.5, p.accent),
            egui::StrokeKind::Outside,
        );
    }
}

fn steady<R: Answered>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let widgets = ui.visuals().widgets.clone();
    let states = &mut ui.visuals_mut().widgets;
    for state in
        [&mut states.noninteractive, &mut states.inactive, &mut states.hovered, &mut states.active, &mut states.open]
    {
        state.bg_stroke = Stroke::NONE;
    }
    let result = add(ui);
    ui.visuals_mut().widgets = widgets;
    let p = IdePalette::of(ui.ctx());
    focus_ring(ui, &p, result.answered());
    result
}

pub(super) fn filled(ui: &mut Ui, enabled: bool, button: egui::Button<'_>) -> egui::Response {
    let p = IdePalette::of(ui.ctx());
    let fill = match pointer(ui, enabled) {
        Pointer::Away => p.accent,
        Pointer::Over => p.accent_hover,
        Pointer::Down => p.accent_pressed,
    };
    steady(ui, |ui| ui.add_enabled(enabled, button.fill(fill)))
}

pub(super) fn outlined(ui: &mut Ui, enabled: bool, button: egui::Button<'_>, border: Color32) -> egui::Response {
    outline(ui, enabled, button, border, |ui, button| ui.add_enabled(enabled, button))
}

pub(super) fn outlined_with<'a, R: Answered>(
    ui: &mut Ui,
    button: egui::Button<'a>,
    border: Color32,
    add: impl FnOnce(&mut Ui, egui::Button<'a>) -> R,
) -> R {
    outline(ui, true, button, border, add)
}

#[expect(clippy::disallowed_methods, reason = "the one place that outlines a button")]
fn outline<'a, R: Answered>(
    ui: &mut Ui,
    live: bool,
    button: egui::Button<'a>,
    border: Color32,
    add: impl FnOnce(&mut Ui, egui::Button<'a>) -> R,
) -> R {
    use egui::class::HasClasses as _;
    let p = IdePalette::of(ui.ctx());
    let selected = button.has_class(&egui::Button::CLASS_SELECTED);
    let rest = if selected { ui.visuals().selection.bg_fill } else { Color32::TRANSPARENT };
    let (fill, border) = match (pointer(ui, live), selected) {
        (Pointer::Away, _) => (rest, border),
        (Pointer::Over, false) => (p.control_hover, p.control_border_hover),
        (Pointer::Down, false) => (p.control_pressed, p.control_border_hover),
        (Pointer::Over, true) => (p.control_selected_hover(rest), p.control_border_hover),
        (Pointer::Down, true) => (p.control_selected_pressed(rest), p.control_border_hover),
    };
    steady(ui, |ui| add(ui, button.fill(fill).stroke(Stroke::new(1.0, border))))
}

pub(super) fn check(ui: &mut Ui, p: &IdePalette, value: &mut bool, name: &str) -> egui::Response {
    let response = framed(ui, p, |ui| ui.checkbox(value, RichText::new(name).font(theme::regular(13.0)).color(p.text)));
    accessibility::name(&response, Role::CheckBox, name);
    response
}

pub(super) fn radio<T: PartialEq>(ui: &mut Ui, p: &IdePalette, value: &mut T, choice: T, name: &str) -> egui::Response {
    let response =
        framed(ui, p, |ui| ui.radio_value(value, choice, RichText::new(name).font(theme::regular(13.0)).color(p.text)));
    accessibility::name(&response, Role::RadioButton, name);
    response
}

pub(super) fn combo(
    ui: &mut Ui,
    p: &IdePalette,
    id: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    shown: &str,
    width: f32,
    choices: impl FnOnce(&mut Ui),
) -> egui::Response {
    let response = framed(ui, p, |ui| {
        ui.spacing_mut().interact_size.y = 26.0;
        egui::ComboBox::from_id_salt(id)
            .selected_text(RichText::new(shown).font(theme::regular(13.0)).color(p.text))
            .width(width)
            .truncate()
            .show_ui(ui, choices)
            .response
    });
    accessibility::name(&response, Role::ComboBox, name);
    response
}

pub(super) fn segmented(ui: &mut Ui, p: &IdePalette, labels: &[&str], selected: Option<usize>) -> Option<usize> {
    let font = theme::regular(13.0);
    let widths: Vec<f32> = labels
        .iter()
        .map(|label| ui.painter().layout_no_wrap((*label).to_owned(), font.clone(), p.text).size().x + 32.0)
        .collect();
    let (outer, _) = ui.allocate_exact_size(vec2(widths.iter().sum(), ROW), egui::Sense::hover());
    ui.painter().rect_stroke(outer, 5, Stroke::new(1.0, p.text_field_border), egui::StrokeKind::Inside);
    let mut chosen = None;
    let mut left = outer.left();
    for (index, (label, width)) in labels.iter().zip(&widths).enumerate() {
        let segment = egui::Rect::from_min_size(egui::pos2(left, outer.top()), vec2(*width, ROW));
        left += width;
        let response = ui.interact(segment, ui.scope_id().with(("segment", *label, index)), egui::Sense::click());
        let on = selected == Some(index);
        accessibility::item(&response, Role::RadioButton, on, label);
        if on {
            ui.painter().rect_filled(segment, 5, p.hover);
            ui.painter().rect_stroke(segment, 5, Stroke::new(1.0, p.text_secondary), egui::StrokeKind::Inside);
        }
        ui.painter().text(segment.center(), egui::Align2::CENTER_CENTER, *label, font.clone(), p.text);
        if response.clicked() && !on {
            chosen = Some(index);
        }
    }
    chosen
}

pub(super) fn solid_scroll_bars<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        let scroll = &mut ui.style_mut().spacing.scroll;
        scroll.dormant_handle_opacity = 0.6;
        scroll.dormant_background_opacity = 0.0;
        add(ui)
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(screen: &mut crate::offscreen::Offscreen, p: &IdePalette, at: egui::Pos2) -> Vec<egui::Rect> {
        let mut rects = Vec::new();
        for events in [vec![egui::Event::PointerMoved(at)], Vec::new(), Vec::new(), Vec::new()] {
            rects.clear();
            screen.step(events, |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let chip = egui::Button::new(RichText::new("Replace All Occurrences").font(theme::regular(12.5)));
                    rects.push(
                        outlined(ui, true, chip.min_size(vec2(0.0, 24.0)).corner_radius(4), p.button_border).rect,
                    );
                    let toggle = egui::Button::new("Keep the Machine Awake").selected(true).min_size(vec2(0.0, 28.0));
                    rects.push(outlined_with(ui, toggle, p.button_border, |ui, button| button.atom_ui(ui)).rect);
                    let off = egui::Button::new("Commit and Push Everything").min_size(vec2(0.0, 30.0));
                    rects.push(outlined(ui, false, off, p.button_border).rect);
                });
            });
        }
        rects
    }

    #[test]
    fn outlined_controls_keep_their_size_and_place_under_the_pointer() {
        let p = IdePalette::zen_dark();
        let mut screen = crate::offscreen::Offscreen::new(vec2(900.0, 120.0), 1.0);
        p.apply(screen.context());
        let resting = row(&mut screen, &p, egui::pos2(5.0, 110.0));
        for rect in resting.clone() {
            assert_eq!(row(&mut screen, &p, rect.center()), resting, "the pointer over {rect:?}");
        }
    }
}
