# ADR-0302: The website is the public front door: one purpose, one stylesheet, no mascot

- **Status:** Accepted (the owner, 2026-11-29)
- **Date:** 2026-11-29
- **Supersedes:** in [ADR-0125](0125-kozo-the-family-mascot.md), the website part of decision 6
  ("Where he appears": the animated pictures on the website, `deploy/releases/site/img/kozo/`, and
  `cargo xtask mascot` writing them) and the consequence that `cargo xtask mascot` is run when he is
  shown on the website. Everything else of ADR-0125 stays: Kozō, his states and variants, and the
  splash, the welcome screen and Zen Toolbox's Projects tab.
- **Relates to:** [ADR-0020](0020-release-server.md) (the release server that serves the website),
  [ADR-0171](0171-releases-from-a-protected-tag-through-gitlab.md) (a release stages its website)

## Context

`https://ide.ifzenelse.space/` has become the project's public front door, now that the repository
is public. The landing page had grown section by section: a download panel, a section on AI agents,
a section on the mascot, a grid of twelve products of which six exist, the release notes of every
product, and the principles at the bottom. Each of the four kinds of page (the landing page, the
changelog, the privacy page and the guide built by `cargo xtask site-docs`) carried its own copy of
the styles, and every page downloaded the Inter font from the server. The owner asked for the design
to be reconsidered as a whole, and said that the mascot is superfluous there.

## Decision

1. **One purpose.** The landing page lets a developer understand what Zen IDE is and install it.
   Above the fold: the name, one sentence of what it is, one install action that fits the visitor's
   system, with the other systems one click away, and a real picture of an IDE. Below it, in this
   order: the IDEs that exist, as cards (the planned ones in one quiet line; the copy states no
   count of products, which would go stale), four reasons that can each be
   checked in the repository, the installation for each system, and how to take part. The latest
   version is one link to the changelog, not a section of release notes.
2. **The mascot leaves the website.** The section about Kozō and `deploy/releases/site/img/kozo/`
   are removed. `cargo xtask mascot` keeps only `--sheet <variant> <folder>`, the contact sheet used
   to review his frames; it no longer writes pictures for the website, and no test checks them.
3. **One stylesheet, one script.** `deploy/releases/site/site.css` holds the whole design, and
   `site.js` the theme choice; the landing page,
   the changelog, the privacy page and the guide's template in `xtask/src/site.rs` link them with a
   relative address (`site.css`, `../site.css`; the same for `site.js`), so that a staged website under
   `/releases/staged-site/<stage>/` shows its own styles too. Pages carry no `<style>` element.
4. **No web font.** Text uses the system's typeface (`system-ui`) and code its monospace face
   (`ui-monospace`), so a page downloads no font. Sizes are in `rem`, so the visitor's text size
   scales the layout.
5. **Colours.** Light and dark follow `prefers-color-scheme` unless the visitor chooses Light or
   Dark with the theme button at the end of every page's navigation (System is the default; each
   press moves System → Light → Dark, and the button's name says the choice and what a press does). The choice sets
   `data-theme` on `<html>`, is applied by a few lines in `<head>` before the first paint, and is
   kept in the browser's `localStorage` only; nothing is sent anywhere, and without JavaScript or
   storage the site follows the system. The product picture follows the theme in use: two images,
   one shown by CSS, both loaded lazily, so the hidden one is not downloaded. The neutrals come from the Zen light
   and dark themes (`crates/platform/theme`). The one accent is the indigo of the Zen IDE mark (the
   ensō tile, `#8B7CF8` to `#4338CA`), not the app's blue (`#3574F0`): on the website the accent
   stands beside the mark in the navigation and in the favicon, and two accents of different hues
   side by side read as two brands. The app keeps its blue; only the website uses the indigo. From
   the mark's hue: the button fill `#5B4FE0` (white text 5.8:1; hover `#5448D8` in light and
   `#6457E6` in dark, pressed `#4C40CF`), links `#4B3FD0` on light (7.0:1) and `#A59BFB` on dark
   (7.4:1), the focus ring `#7B6EF6` (3.8:1 and 4.6:1 against the page), and a tint of the same
   indigo behind chips and the current chapter. Translucency and press feedback have fallbacks for
   `prefers-reduced-transparency`, `prefers-contrast: more` and `prefers-reduced-motion`. There are
   no scroll effects and no looping animation.
6. **Links to other sites open in a new tab** (`target="_blank"`, `rel="noopener noreferrer"`), with a
   visually hidden "(opens in a new tab)" and, except on buttons, a small arrow; links within the
   site, `https://ide.ifzenelse.space` included, stay in the tab. The static pages carry it in
   their HTML, the guide's builder and the changelog's renderer decide it from the address.
7. **Nothing from elsewhere.** The pages load nothing from another host: no fonts, scripts,
   stylesheets or analytics. The install commands are in the HTML and work without JavaScript; the
   script only finds the newest downloads in `/releases/manifest.json` and picks the visitor's
   system. A test in `xtask/src/site.rs` checks the shared stylesheet, the absence of external
   resources and fonts, the skip link and the independence notice on every page.
8. **The picture is real.** The product picture is a snapshot of an IDE's own window
   (`ZEN_UI_SCREENSHOT`, [docs/behaviour.md](../behaviour.md)) on a neutral sample project, in the
   light and the dark theme; never a mock-up.

## Consequences

- `/fonts/` is still served by Caddy from `assets/fonts` (deploy/releases/README.md), but no page of
  the website uses it any more; the fonts' licence files stay there for anyone who follows an old
  link.
- A new product is added to the landing page's family list and, when it exists, gets its icon from
  `/icons/products/`.
- Changing the website's look is a change to `site.css`; a page that needs a style of its own adds
  it there.
