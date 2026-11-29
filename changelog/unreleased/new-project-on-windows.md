## ides

### Fixed

- **New Project** keeps one width whichever kind of project is chosen and always fits its window:
  long hints under a field (such as the Go page's Environment hint) wrap, long field labels are
  shortened with the full text on hover, and in a small window the form scrolls instead of being
  cut off on both sides.
- On Windows, the default project location is in your user folder (`%USERPROFILE%\Projects`),
  written with backslashes, instead of `/Projects` at the root of the drive, which New Project
  refused as not a full path. Every other place that uses the home folder (`~` in paths, the
  terminal's starting folder, tools found under it) now finds it on Windows too.
