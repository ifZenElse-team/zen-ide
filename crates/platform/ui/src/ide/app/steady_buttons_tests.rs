use std::collections::HashMap;

use egui::accesskit::{NodeId, Role, TreeUpdate};
use serde_json::json;

use super::tests::{ask_on, themed_app, window_project};
use super::*;
use crate::accessibility::accessible_name;

const SIZE: egui::Vec2 = egui::vec2(1280.0, 800.0);

const DIALOGS: &[(&str, &str)] = &[
    ("view.ideZoom.open", ""),
    ("view.newProject.open", ""),
    ("view.commandLineLauncher.open", ""),
    ("view.associateFileType.open", ""),
    ("view.editorConfig.new", ""),
    ("view.inspectCode.open", ""),
    ("view.gotoLine.open", ""),
    ("view.invalidateCaches.open", ""),
    ("view.localHistory.putLabel", ""),
    ("view.fileTemplates.saveAs", ""),
    ("view.layout.saveAsNew", ""),
    ("view.findInFiles.open", "println"),
    ("view.macro.edit", ""),
    ("view.collectLogs.open", ""),
    ("view.debugLogSettings.open", ""),
    ("view.specialFiles.open", ""),
];

struct Fixture {
    _dir: tempfile::TempDir,
    app: IdeApp,
    screen: crate::offscreen::Offscreen,
}

impl Fixture {
    fn new() -> Self {
        zen_i18n::register(crate::toolbox::LOCALES);
        zen_i18n::register(zen_workbench::LOCALES);
        zen_i18n::set_language(Some("en"));
        let dir = tempfile::Builder::new().prefix("steady").tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let (project, file) = window_project(&root);
        std::fs::write(root.join("settings.json"), "{}").unwrap();
        let app = themed_app(&root, vec![project]);
        app.shared.settings.lock().unwrap().autosave_on_idle = false;
        let mut fixture = Self { _dir: dir, app, screen: crate::offscreen::Offscreen::new(SIZE, 1.0) };
        fixture.steps(30);
        let params = json!({ "command": "file.document.open", "params": { "path": file } });
        ask_on(&mut fixture.screen, &mut fixture.app, "dispatch_command", params);
        fixture.steps(5);
        fixture
    }

    fn run_action(&mut self, action: &str) -> Result<(), String> {
        let (sender, answer) = std::sync::mpsc::channel();
        let ctx = self.screen.context().clone();
        let reply = Box::new(move |result: Result<serde_json::Value, String>| {
            let _ = sender.send(result);
        });
        self.app.route(&ctx, "run_action", &json!({ "action": action }), reply);
        for _ in 0..5 {
            if let Ok(result) = answer.try_recv() {
                self.steps(5);
                return result.map(drop);
            }
            self.step(Vec::new());
        }
        Err("no answer".to_owned())
    }

    fn settle(&mut self) {
        for _ in 0..100 {
            self.steps(3);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    fn step(&mut self, events: Vec<egui::Event>) {
        let app = &mut self.app;
        self.screen.step(events, |ui| {
            app.logic(ui.ctx());
            app.ui(ui);
        });
    }

    fn steps(&mut self, count: usize) {
        for _ in 0..count {
            self.step(Vec::new());
        }
    }

    fn hover(&mut self, at: egui::Pos2) {
        self.step(vec![egui::Event::PointerMoved(at)]);
        self.steps(3);
    }

    fn tree(&mut self) -> TreeUpdate {
        let app = &mut self.app;
        self.screen.accessibility_tree(|ui| {
            app.logic(ui.ctx());
            app.ui(ui);
        })
    }

    fn widgets(&mut self) -> Widgets {
        let tree = self.tree();
        Widgets::of(&tree, &self.screen.context().clone())
    }

    fn unsteady_buttons(&mut self) -> Option<Vec<String>> {
        self.hover(egui::pos2(SIZE.x - 2.0, SIZE.y - 2.0));
        let resting = self.widgets();
        if resting.buttons.is_empty() {
            return None;
        }
        let mut unsteady = Vec::new();
        for (name, center) in &resting.buttons {
            self.hover(*center);
            let hovered = self.widgets();
            let moved = resting.rects.iter().any(|(node, rect)| hovered.rects.get(node) != Some(rect));
            if moved {
                unsteady.push(name.clone());
            }
        }
        Some(unsteady)
    }
}

struct Widgets {
    rects: HashMap<NodeId, egui::Rect>,
    buttons: Vec<(String, egui::Pos2)>,
}

impl Widgets {
    fn of(tree: &TreeUpdate, ctx: &egui::Context) -> Self {
        let mut rects = HashMap::new();
        let mut buttons = Vec::new();
        for (id, node) in &tree.nodes {
            let Some(bounds) = node.bounds() else { continue };
            let rect = egui::Rect::from_min_max(
                egui::pos2(bounds.x0 as f32, bounds.y0 as f32),
                egui::pos2(bounds.x1 as f32, bounds.y1 as f32),
            );
            if !floats(ctx, rect.center()) {
                continue;
            }
            rects.insert(*id, rect);
            if node.role() == Role::Button && !node.is_disabled() {
                let name = accessible_name(node, &tree.nodes).unwrap_or_default();
                buttons.push((name, rect.center()));
            }
        }
        buttons.sort_by(|a, b| a.1.x.total_cmp(&b.1.x).then(a.1.y.total_cmp(&b.1.y)));
        Self { rects, buttons }
    }
}

fn floats(ctx: &egui::Context, at: egui::Pos2) -> bool {
    let Some(layer) = ctx.layer_id_at(at) else { return false };
    let area = ctx.memory(|memory| memory.area_rect(layer.id));
    layer.order != egui::Order::Background && area.is_some_and(|area| area.contains(at) && area.size() != SIZE)
}

#[test]
fn every_dialog_keeps_its_widgets_in_place_under_the_pointer() {
    let (mut unsteady, mut closed) = (Vec::new(), Vec::new());
    for (action, typed) in DIALOGS {
        let mut f = Fixture::new();
        if let Err(error) = f.run_action(action) {
            closed.push(format!("{action}: {error}"));
            continue;
        }
        if !typed.is_empty() {
            f.step(vec![egui::Event::Text((*typed).to_owned())]);
            f.settle();
        }
        let Some(buttons) = f.unsteady_buttons() else {
            closed.push(format!("{action}: no floating buttons"));
            continue;
        };
        unsteady.extend(buttons.into_iter().map(|name| format!("{action}: {name}")));
    }
    assert!(closed.is_empty() && unsteady.is_empty(), "no dialog: {closed:#?}; widgets move over: {unsteady:#?}");
}
