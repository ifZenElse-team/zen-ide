## ides

### Fixed

- Outlined buttons keep their size under the pointer everywhere, so the buttons beside them no
  longer shift: in dialogs (Invalidate Caches, Find in Files, Rename, New Project, Zoom IDE and
  the others), in the Git workspace and the merge conflict view, in the Caffeine tool window and
  in the Find results.

## repository

### Changed

- `clippy.toml` disallows `egui::Button::stroke`; an outlined button goes through
  `form::outlined` in zen-ui, and a test hovers every button of the dialogs the tests can open
  and checks that no widget moves.
