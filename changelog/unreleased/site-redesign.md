## repository

### Changed

- The website is redesigned as the project's front door (ADR-0302): one install action that fits
  the visitor's system, a real picture of GoGarden in light and dark, the IDEs that exist, four
  reasons, the installation for each system and how to take part. Light and dark follow the
  system; one stylesheet, `deploy/releases/site/site.css`, serves the landing page, the changelog,
  the privacy page and the guide (`cargo xtask site-docs`), whose chapters now link to the previous
  and next one. The pages use the system's fonts and load nothing from another host. The
  accent is the indigo of the Zen IDE mark, and a theme button in the navigation (System,
  Light, Dark) is kept in the browser.
- The install panes for macOS, Linux and Windows have one structure: Zen Toolbox first, then every
  released IDE for that system as a direct download, read from the release list.
- A link to another site opens in a new tab, says so to screen readers and shows a small arrow;
  links within the site stay in the tab. The guide's chapters do the same for their own links.

### Removed

- Kozō's section and pictures on the website (`deploy/releases/site/img/kozo/`); he stays in the
  IDEs and Zen Toolbox. `cargo xtask mascot` keeps only `--sheet <variant> <folder>`.
