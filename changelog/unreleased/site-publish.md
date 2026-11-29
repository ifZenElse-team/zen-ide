## repository

### Added

- The workflow Site (`.github/workflows/site.yml`) publishes only the website and its guide, of a
  commit of `main`, with one approval in the new environment `site`, which holds the release
  server's upload token and never the signing key (ADR-0303). The manifest, the plug-in catalog,
  the changelogs and the artifacts stay as they are. `cargo xtask site-ci build | stage | live`
  runs it, also on a maintainer's machine, and `zen-releases release-site` makes live only a stage
  named `site-<...>` that holds nothing but a website.
- Every website carries `site.json`, the commit it was built from.

### Changed

- A release whose commit is older than the live website's keeps the live website instead of
  rolling it back, and refuses to go live when a newer website went live after it was staged.
