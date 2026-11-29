use egui::accesskit::{Role, TreeUpdate};
use egui::{Event, Key, Modifiers, Rect, pos2, vec2};
use serde_json::json;

use super::tests::{ask_on, themed_app};
use super::*;
use crate::accessibility::accessible_name;

const SIZE: egui::Vec2 = vec2(1280.0, 800.0);
const OPEN: usize = 12;
const RECENT: usize = 10;

struct Fixture {
    _dir: tempfile::TempDir,
    app: IdeApp,
    screen: crate::offscreen::Offscreen,
    project: PathBuf,
}

struct Shown {
    actions_bottom: f32,
    heading: Option<Rect>,
    rows: Vec<(String, Rect, bool)>,
    popup: Rect,
}

fn repository(path: &Path, branch: &str) {
    std::fs::create_dir_all(path.join(".git")).unwrap();
    std::fs::write(path.join(".git/HEAD"), format!("ref: refs/heads/{branch}\n")).unwrap();
}

fn bounds(node: &egui::accesskit::Node) -> Option<Rect> {
    let b = node.bounds()?;
    Some(Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32)))
}

impl Fixture {
    fn new() -> Self {
        zen_i18n::register(crate::toolbox::LOCALES);
        zen_i18n::register(zen_workbench::LOCALES);
        zen_i18n::set_language(Some("en"));
        let dir = tempfile::Builder::new().prefix("switcher").tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let open: Vec<PathBuf> = (0..OPEN).map(|n| root.join(format!("open-{n:02}"))).collect();
        let recent: Vec<PathBuf> = (0..RECENT).map(|n| root.join(format!("recent-{n:02}"))).collect();
        for path in open.iter().chain(&recent) {
            std::fs::create_dir_all(path).unwrap();
            std::fs::write(path.join("main.go"), "package main\n").unwrap();
            repository(path, "main");
        }
        let listed: Vec<serde_json::Value> = recent
            .iter()
            .enumerate()
            .map(|(n, path)| json!({ "path": path, "opened": RECENT - n, "open": false }))
            .collect();
        std::fs::write(root.join("recent.json"), json!({ "projects": listed }).to_string()).unwrap();
        std::fs::write(root.join("settings.json"), "{}").unwrap();
        let project = open[OPEN - 1].clone();
        let app = themed_app(&root, open);
        app.shared.settings.lock().unwrap().autosave_on_idle = false;
        let mut fixture = Self { _dir: dir, app, screen: crate::offscreen::Offscreen::new(SIZE, 1.0), project };
        fixture.steps(30);
        let opened = fixture.popup();
        assert_eq!(opened["window"]["popups"], json!(["projects"]), "{opened}");
        let listed = opened["result"]["projects"].as_array().unwrap();
        assert_eq!(listed.len(), OPEN + RECENT, "{opened}");
        fixture.steps(5);
        fixture
    }

    fn popup(&mut self) -> serde_json::Value {
        let params = json!({ "action": "view.projects.popup", "project": self.project });
        ask_on(&mut self.screen, &mut self.app, "run_action", params)
    }

    fn step(&mut self, events: Vec<Event>) {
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

    fn key(&mut self, key: Key) {
        self.step(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
        self.steps(30);
    }

    fn tree(&mut self) -> TreeUpdate {
        let app = &mut self.app;
        self.screen.accessibility_tree(|ui| {
            app.logic(ui.ctx());
            app.ui(ui);
        })
    }

    fn shown(&mut self) -> Shown {
        let tree = self.tree();
        let name = |node| accessible_name(node, &tree.nodes).unwrap_or_default();
        let actions: Vec<Rect> = tree
            .nodes
            .iter()
            .filter(|(_, node)| {
                node.role() == Role::MenuItem && [t!("ide-menu-open"), t!("ide-menu-clone")].contains(&name(node))
                    || node.role() == Role::TextInput && name(node) == t!("ide-projects-search")
            })
            .filter_map(|(_, node)| bounds(node))
            .collect();
        let actions_bottom = actions.iter().map(|rect| rect.bottom()).fold(f32::NEG_INFINITY, f32::max);
        let heading = tree
            .nodes
            .iter()
            .find(|(_, node)| node.role() == Role::Heading && name(node) == t!("ide-menu-recent-projects"))
            .and_then(|(_, node)| bounds(node));
        let mut rows: Vec<(String, Rect, bool)> = tree
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == Role::ListBoxOption)
            .filter_map(|(_, node)| Some((name(node), bounds(node)?, node.is_selected() == Some(true))))
            .collect();
        rows.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
        let ctx = self.screen.context().clone();
        let layer = actions.first().and_then(|rect| ctx.layer_id_at(rect.center())).expect("the switcher is drawn");
        let popup = ctx.memory(|memory| memory.area_rect(layer.id)).expect("the switcher has an area");
        Shown { actions_bottom, heading, rows, popup }
    }
}

impl Shown {
    fn visible(&self, name: &str, rect: Rect) -> bool {
        let floor = if name.starts_with("recent-") {
            self.heading.map_or(self.actions_bottom, |heading| heading.bottom().max(self.actions_bottom))
        } else {
            self.actions_bottom
        };
        rect.top() >= floor - 0.5 && rect.bottom() <= self.popup.bottom().min(SIZE.y) + 0.5
    }

    fn selected(&self) -> Option<&(String, Rect, bool)> {
        self.rows.iter().find(|(_, _, selected)| *selected)
    }

    fn report(&self) -> String {
        let rows: Vec<String> = self
            .rows
            .iter()
            .map(|(name, rect, selected)| {
                format!("{name} y {:.0}..{:.0}{}", rect.top(), rect.bottom(), if *selected { " selected" } else { "" })
            })
            .collect();
        format!(
            "popup {:?}, actions end {:.0}, Recent Projects {:?}, rows:\n{}",
            self.popup,
            self.actions_bottom,
            self.heading.map(|h| (h.top(), h.bottom())),
            rows.join("\n")
        )
    }
}

#[test]
fn many_open_projects_leave_every_recent_one_reachable_by_keys_and_wheel() {
    let mut f = Fixture::new();
    let start = f.shown();
    assert!(start.popup.bottom() <= SIZE.y, "the popup ends inside the window: {}", start.report());
    let whole = start.rows.iter().filter(|(name, rect, _)| start.visible(name, *rect)).count();
    assert!(whole >= 3, "at least three whole rows are shown: {}", start.report());

    let mut walked = Vec::new();
    for _ in 0..2 + OPEN + RECENT {
        f.key(Key::ArrowDown);
        let shown = f.shown();
        if let Some((name, rect, _)) = shown.selected() {
            assert!(shown.visible(name, *rect), "{name} is scrolled into view: {}", shown.report());
            walked.push(name.clone());
        }
    }
    let expected: Vec<String> =
        (0..OPEN).map(|n| format!("open-{n:02}")).chain((0..RECENT).map(|n| format!("recent-{n:02}"))).collect();
    assert_eq!(walked, expected, "Down walks the open projects, then the recent ones");
    let end = f.shown();
    assert!(end.popup.bottom() <= SIZE.y, "the popup still ends inside the window: {}", end.report());

    for _ in 0..RECENT {
        f.key(Key::ArrowUp);
    }
    let back = f.shown();
    let (name, rect, _) = back.selected().expect("a row is selected");
    assert_eq!(name, &format!("open-{:02}", OPEN - 1), "Up crosses back into the open projects");
    assert!(back.visible(name, *rect), "{}", back.report());

    f.key(Key::Escape);
    assert!(f.app.shared.state().windows.len() == OPEN);
    let again = f.popup();
    assert_eq!(again["window"]["popups"], json!(["projects"]), "{again}");
    f.steps(5);
    let fresh = f.shown();
    let first = &fresh.rows[0];
    assert!(first.0 == "open-00" && fresh.visible(&first.0, first.1), "it opens at the top: {}", fresh.report());
    let over = pos2(fresh.popup.center().x, (fresh.actions_bottom + fresh.popup.bottom()) / 2.0);
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -4000.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::NONE,
    };
    f.step(vec![Event::PointerMoved(over)]);
    f.step(vec![wheel]);
    f.steps(10);
    let wheeled = f.shown();
    let last = format!("recent-{:02}", RECENT - 1);
    let (_, rect, _) = wheeled.rows.iter().find(|(name, _, _)| *name == last).unwrap();
    assert!(wheeled.visible(&last, *rect), "the wheel reaches the last recent project: {}", wheeled.report());

    f.step(vec![Event::Text("recent-03".to_owned())]);
    f.steps(30);
    let filtered = f.shown();
    let (name, rect, _) = filtered.selected().expect("the best match is selected");
    assert_eq!(name, "recent-03", "{}", filtered.report());
    assert!(filtered.visible(name, *rect), "{}", filtered.report());
    assert_eq!(filtered.popup, wheeled.popup, "the popup keeps its size while filtering");

    f.key(Key::Escape);
    f.key(Key::Escape);
    assert_eq!(f.popup()["result"]["filter"], "", "Escape clears the filter, then closes");
    f.steps(5);
    f.key(Key::ArrowUp);
    assert_eq!(f.shown().selected().map(|row| row.0.clone()), Some(last), "Up from nothing picks the last row");
    f.key(Key::Enter);
    f.steps(30);
    assert_eq!(f.app.shared.state().windows.len(), OPEN + 1, "Enter opens the recent project");
}
