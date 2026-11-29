## ides

### Fixed

- The HTTP Client, ClickHouse connections and external database drivers are told the IDE's own
  name and version (`ZenIDE-HttpClient/<version> (GoGarden)`) instead of `0.0.0`.

## repository

### Changed

- The product's version reaches the platform from the application only, through `IdeProduct` and
  `zen_net::set_product`; `cargo xtask layers` fails when a platform crate or a language module
  takes `CARGO_PKG_VERSION` or `ZEN_BUILD_VERSION` itself. `docs/building.md` says where the
  version comes from and how to set it.
