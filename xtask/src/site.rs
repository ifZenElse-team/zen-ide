use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use pulldown_cmark::{CowStr, Event, Options, Parser, Tag, TagEnd, html};
use regex::Regex;

static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\([^)]*\)").expect("a valid pattern"));

struct Page {
    slug: String,
    title: String,
    summary: String,
    body: String,
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let out = args.first().map_or_else(|| PathBuf::from("deploy/releases/site/docs"), PathBuf::from);
    let mut pages = read_guide(Path::new("docs/guide"))?;
    pages.push(shortcuts_page()?);
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).map_err(|error| format!("cannot create {}: {error}", out.display()))?;
    for (at, page) in pages.iter().enumerate() {
        let html = layout(&pages, Some(at), &format!("<h1>{}</h1>\n{}", escape(&page.title), page.body));
        write(&out.join(format!("{}.html", page.slug)), &html)?;
    }
    let mut index = String::from(
        "<h1>Documentation</h1>\n<p class=\"lead\">How to use the Zen IDEs and Zen Toolbox. New here? Start with \
         <a href=\"getting-started.html\">Getting started</a>.</p>\n<div class=\"cards\">\n",
    );
    for page in &pages {
        index.push_str(&format!(
            "<a class=\"card\" href=\"{}.html\"><strong>{}</strong><span>{}</span></a>\n",
            page.slug,
            escape(&page.title),
            escape(&page.summary)
        ));
    }
    index.push_str("</div>\n");
    write(&out.join("index.html"), &layout(&pages, None, &index))?;
    println!("Wrote {} pages to {}.", pages.len() + 1, out.display());
    Ok(())
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn read_guide(folder: &Path) -> Result<Vec<Page>, String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .map_err(|error| format!("cannot read {}: {error}", folder.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension().is_some_and(|extension| extension == "md")
                && path.file_name().is_some_and(|name| name.to_string_lossy().as_bytes()[0].is_ascii_digit())
        })
        .collect();
    files.sort();
    files
        .iter()
        .map(|path| {
            let text = std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
            let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
            let slug = stem.split_once('-').map_or(stem.as_str(), |(_, rest)| rest).to_owned();
            page(slug, &text).ok_or_else(|| format!("{}: the first line must be `# Title`", path.display()))
        })
        .collect()
}

fn page(slug: String, text: &str) -> Option<Page> {
    let (first, rest) = text.split_once('\n')?;
    let title = first.strip_prefix("# ")?.trim().to_owned();
    let summary = rest.trim_start().split("\n\n").next().unwrap_or_default().replace('\n', " ");
    let summary = LINK.replace_all(&summary, "$1").replace(['*', '`'], "").trim().to_owned();
    let mut body = String::new();
    let mut external = Vec::new();
    let events =
        Parser::new_ext(rest, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH).map(|event| match event {
            Event::Start(Tag::Link { dest_url, title, .. }) if is_external(&dest_url) => {
                external.push(true);
                let title = if title.is_empty() { String::new() } else { format!(" title=\"{}\"", escape(&title)) };
                Event::Html(CowStr::from(format!("<a href=\"{}\"{title}{NEW_TAB}>", escape(&dest_url))))
            }
            Event::Start(Tag::Link { .. }) => {
                external.push(false);
                event
            }
            Event::End(TagEnd::Link) if external.pop() == Some(true) => {
                Event::Html(CowStr::from(format!("{NEW_TAB_NOTE}</a>")))
            }
            other => other,
        });
    html::push_html(&mut body, events);
    Some(Page { slug, title, summary, body })
}

const NEW_TAB: &str = " target=\"_blank\" rel=\"noopener noreferrer\"";

const NEW_TAB_NOTE: &str = "<span class=\"visually-hidden\"> (opens in a new tab)</span><svg class=\"ext\" viewBox=\"0 0 12 12\" aria-hidden=\"true\" focusable=\"false\"><path d=\"M4.5 2.5h5v5M9.5 2.5 3 9\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.4\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></svg>";

fn is_external(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")) else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !host.eq_ignore_ascii_case("ide.ifzenelse.space")
}

fn shortcuts_page() -> Result<Page, String> {
    let messages =
        std::fs::read_to_string("crates/platform/ui/locales/en/ui.ftl").map_err(|error| error.to_string())?;
    let message = |id: &str| -> Option<String> {
        messages.lines().find_map(|line| line.strip_prefix(&format!("{id} = ")).map(str::to_owned))
    };
    let name = |action: &str| -> String {
        let (base, extend) = match action.strip_suffix("+extend") {
            Some(base) => (base, true),
            None => (action, false),
        };
        let title = message(&format!("keymap-{}", base.replace(['.', '/'], "-"))).unwrap_or_else(|| action.to_owned());
        if extend { format!("{title} with Selection") } else { title }
    };
    let keymap = zen_core::keymap::Keymap::default_macos();
    let mut markdown = String::from(
        "The default keymap of GoGarden on macOS. Change any shortcut in Settings → Keymap.\n\n\
         Search Everywhere also opens with **⇧ pressed twice**.\n\n",
    );
    for (index, group) in zen_core::keymap::GROUPS.iter().enumerate() {
        let rows: Vec<String> = keymap
            .bindings()
            .into_iter()
            .filter(|binding| zen_core::keymap::group_of(&binding.action) == index && !binding.keystrokes.is_empty())
            .map(|binding| {
                let keys: Vec<String> = binding.keystrokes.iter().map(|key| format!("`{key}`")).collect();
                format!("| {} | {} |", name(&binding.action), keys.join(" "))
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        markdown.push_str(&format!(
            "## {}\n\n| Action | Shortcut |\n|---|---|\n{}\n\n",
            message(group).unwrap_or_default(),
            rows.join("\n")
        ));
    }
    page("keyboard-shortcuts".to_owned(), &format!("# Keyboard shortcuts\n\n{markdown}"))
        .ok_or_else(|| "the shortcuts page".to_owned())
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn layout(pages: &[Page], current: Option<usize>, content: &str) -> String {
    let page = current.and_then(|at| pages.get(at));
    let title = page.map_or_else(|| "Documentation".to_owned(), |page| page.title.clone());
    let description = page.map_or_else(|| DESCRIPTION.to_owned(), |page| page.summary.clone());
    let mut menu = String::from("<li><a href=\"index.html\"");
    if current.is_none() {
        menu.push_str(" aria-current=\"page\"");
    }
    menu.push_str(">Overview</a></li>\n");
    for (at, entry) in pages.iter().enumerate() {
        menu.push_str(&format!(
            "<li><a href=\"{}.html\"{}>{}</a></li>\n",
            entry.slug,
            if current == Some(at) { " aria-current=\"page\"" } else { "" },
            escape(&entry.title)
        ));
    }
    TEMPLATE
        .replace("{title}", &escape(&title))
        .replace("{description}", &escape(&description))
        .replace("{menu}", &menu)
        .replace("{content}", content)
        .replace("{pager}", &pager(pages, current))
}

const DESCRIPTION: &str = "How to use the Zen IDEs and Zen Toolbox.";

fn pager(pages: &[Page], current: Option<usize>) -> String {
    let Some(at) = current else { return String::new() };
    let link = |class: &str, label: &str, page: &Page| {
        format!(
            "<a class=\"{class}\" href=\"{}.html\" rel=\"{class}\"><span>{label}</span><strong>{}</strong></a>",
            page.slug,
            escape(&page.title)
        )
    };
    let previous = at.checked_sub(1).and_then(|before| pages.get(before)).map(|page| link("prev", "Previous", page));
    let next = pages.get(at + 1).map(|page| link("next", "Next", page));
    if previous.is_none() && next.is_none() {
        return String::new();
    }
    format!(
        "<nav class=\"pager\" aria-label=\"Chapters\">{}{}</nav>",
        previous.unwrap_or_default(),
        next.unwrap_or_default()
    )
}

const TEMPLATE: &str = r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} · Zen IDE</title>
<meta name="description" content="{description}">
<meta name="color-scheme" content="light dark">
<meta name="theme-color" content="#FBFBFC" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#161719" media="(prefers-color-scheme: dark)">
<link rel="icon" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'%3E%3Cdefs%3E%3ClinearGradient id='g' x1='0' y1='0' x2='1' y2='1'%3E%3Cstop offset='0' stop-color='%238B7CF8'/%3E%3Cstop offset='1' stop-color='%234338CA'/%3E%3C/linearGradient%3E%3C/defs%3E%3Crect width='64' height='64' rx='18' fill='url(%23g)'/%3E%3Cpath d='M35 16.3A16 16 0 1 1 23.4 18.5' fill='none' stroke='%23fff' stroke-width='5.4' stroke-linecap='round'/%3E%3C/svg%3E">
<link rel="stylesheet" href="../site.css">
<script>(function () { var root = document.documentElement; root.classList.add("js"); try { var theme = localStorage.getItem("zen-theme"); if (theme === "light" || theme === "dark") root.setAttribute("data-theme", theme); } catch (e) {} })();</script>
</head>
<body>
<a class="skip" href="#main">Skip to content</a>

<header class="nav">
  <div class="wrap">
    <a class="brand" href="/" aria-label="Zen IDE, home">
      <svg viewBox="0 0 64 64" aria-hidden="true">
        <defs><linearGradient id="zen-tile" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#8B7CF8"/><stop offset="1" stop-color="#4338CA"/></linearGradient></defs>
        <rect width="64" height="64" rx="18" fill="url(#zen-tile)"/>
        <path d="M35 16.28A16 16 0 1 1 23.43 18.49" fill="none" stroke="#fff" stroke-width="5.44" stroke-linecap="round"/>
        <circle cx="23.43" cy="18.49" r="3.81" fill="#fff"/>
      </svg>
      <span>Zen IDE</span>
    </a>
    <nav aria-label="Site">
      <ul class="nav-links">
        <li class="wide"><a href="/#products">Products</a></li>
        <li><a href="/docs/" aria-current="page">Docs</a></li>
        <li class="wide"><a href="/changelog.html">Changelog</a></li>
        <li class="roomy"><a href="https://github.com/ifZenElse-team/zen-ide" target="_blank" rel="noopener noreferrer">GitHub<span class="visually-hidden"> (opens in a new tab)</span><svg class="ext" viewBox="0 0 12 12" aria-hidden="true" focusable="false"><path d="M4.5 2.5h5v5M9.5 2.5 3 9" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg></a></li>
      </ul>
    </nav>
    <button type="button" class="theme-toggle" data-theme-toggle data-choice="system" aria-label="Theme: System. Switch to Light" title="Theme: System. Switch to Light">
      <svg class="i-system" viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="6.25" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M10 3.75a6.25 6.25 0 0 1 0 12.5Z" fill="currentColor"/></svg>
      <svg class="i-light" viewBox="0 0 20 20" aria-hidden="true"><circle cx="10" cy="10" r="3.4" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M10 2.25v1.9M10 15.85v1.9M2.25 10h1.9M15.85 10h1.9M4.52 4.52l1.34 1.34M14.14 14.14l1.34 1.34M4.52 15.48l1.34-1.34M14.14 5.86l1.34-1.34" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/></svg>
      <svg class="i-dark" viewBox="0 0 20 20" aria-hidden="true"><path d="M15.9 12.6A6.6 6.6 0 0 1 7.4 4.1a6.6 6.6 0 1 0 8.5 8.5Z" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/></svg>
    </button>
    <a class="button small" href="/#install">Install</a>
  </div>
</header>

<div class="wrap docs">
  <aside id="chapters">
    <nav aria-label="Documentation">
      <h2 class="label">Chapters</h2>
      <ul>
{menu}      </ul>
    </nav>
  </aside>
  <main id="main" class="doc">
    <a class="to-chapters" href="#chapters">All chapters</a>
{content}
{pager}
  </main>
</div>

<footer class="footer">
  <div class="wrap">
    <ul class="footer-links">
      <li><a href="/docs/">Documentation</a></li>
      <li><a href="/changelog.html">Changelog</a></li>
      <li><a href="/privacy/">Privacy</a></li>
      <li><a href="https://github.com/ifZenElse-team/zen-ide" target="_blank" rel="noopener noreferrer">GitHub<span class="visually-hidden"> (opens in a new tab)</span><svg class="ext" viewBox="0 0 12 12" aria-hidden="true" focusable="false"><path d="M4.5 2.5h5v5M9.5 2.5 3 9" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg></a></li>
      <li><a href="https://github.com/ifZenElse-team/zen-ide#license" target="_blank" rel="noopener noreferrer">Licence<span class="visually-hidden"> (opens in a new tab)</span><svg class="ext" viewBox="0 0 12 12" aria-hidden="true" focusable="false"><path d="M4.5 2.5h5v5M9.5 2.5 3 9" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/></svg></a></li>
    </ul>
    <p>Zen IDE is made by <strong>ifzenelse</strong>. Code licensed under MIT or Apache-2.0, at your option.</p>
    <p class="legal">Rust is a trademark of the Rust Foundation. Oracle, Java, MySQL, and NetSuite are registered trademarks of Oracle and/or its affiliates. Kotlin® is a registered trademark of the Kotlin Foundation. Other names may be trademarks of their respective owners. Zen IDE is an independent project and is not affiliated with, sponsored by or endorsed by any of them or by any other IDE vendor.</p>
  </div>
</footer>
<script src="../site.js" defer></script>
</body>
</html>
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_has_a_title_a_summary_and_html() {
        let page = page(
            "editor".to_owned(),
            "# The editor\n\nTyping, **selecting** and `code`.\n\n| A | B |\n|---|---|\n| 1 | 2 |\n",
        )
        .unwrap();
        assert_eq!(page.title, "The editor");
        assert_eq!(page.summary, "Typing, selecting and code.");
        let linked = super::page("x".to_owned(), "# X\n\nInstall it from [Zen Toolbox](13-toolbox.md).\n").unwrap();
        assert_eq!(linked.summary, "Install it from Zen Toolbox.");
        assert!(page.body.contains("<table>"));
        assert!(page.body.contains("<strong>selecting</strong>"));
        assert!(super::page("x".to_owned(), "No title\n").is_none());
    }

    fn sample(slug: &str, title: &str) -> Page {
        page(slug.to_owned(), &format!("# {title}\n\nAbout {title}.\n")).unwrap()
    }

    const NOTICE: &str = "Zen IDE is an independent project and is not affiliated with, sponsored by or endorsed by";

    fn assert_theme_choice(html: &str, file: &str) {
        let (head, body) = html.split_once("</head>").unwrap_or_default();
        assert!(
            head.contains("localStorage.getItem(\"zen-theme\")"),
            "{file}: the theme is set before the first paint"
        );
        let navigation = body.split("</header>").next().unwrap_or_default();
        assert!(
            navigation.contains("class=\"theme-toggle\" data-theme-toggle"),
            "{file}: the theme choice in the navigation"
        );
        assert!(
            navigation.contains("aria-label=\"Theme: System. Switch to Light\""),
            "{file}: its name says what a press does"
        );
        assert_eq!(html.matches("data-theme-toggle").count(), 1, "{file}: one theme choice on a page");
    }

    fn texts<'a>(html: &'a str, open: &str, close: &str) -> Vec<&'a str> {
        html.split(open)
            .skip(1)
            .filter_map(|rest| rest.split_once('>'))
            .filter_map(|(_, rest)| rest.split(close).next())
            .collect()
    }

    #[test]
    fn the_landing_page_shows_the_released_ides_and_states_no_count_of_them() {
        let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("../deploy/releases/site");
        let html = std::fs::read_to_string(site.join("index.html")).unwrap();
        let cards: Vec<(String, String)> = html
            .split("<li class=\"product\"><img src=\"/icons/products/")
            .skip(1)
            .map(|card| {
                let id = card.split(".svg").next().unwrap_or_default().to_owned();
                let name = card.split("<h3>").nth(1).and_then(|rest| rest.split("</h3>").next()).unwrap_or_default();
                (id, name.to_owned())
            })
            .collect();
        let released: Vec<(String, String)> =
            crate::release::IDES.iter().map(|(id, name, _)| ((*id).to_owned(), (*name).to_owned())).collect();
        assert_eq!(cards, released, "a card for every released IDE, in the release order");
        const NUMBERS: [&str; 19] = [
            "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen",
            "fourteen", "fifteen", "twenty", "dozen", "dozens", "hundred", "hundreds",
        ];
        for file in ["index.html", "changelog.html", "privacy/index.html"] {
            let html = std::fs::read_to_string(site.join(file)).unwrap();
            let html: String = html
                .split("<script")
                .enumerate()
                .map(
                    |(at, part)| if at == 0 { part } else { part.split_once("</script>").map_or("", |(_, rest)| rest) },
                )
                .collect();
            let mut copy = texts(&html, "<h1", "</h1>");
            copy.extend(texts(&html, "<h2", "</h2>"));
            copy.extend(texts(&html, "<h3", "</h3>"));
            copy.extend(texts(&html, "<p class=\"lead\"", "</p>"));
            copy.extend(texts(&html, "<title", "</title>"));
            copy.extend(
                html.split("name=\"description\" content=\"").skip(1).filter_map(|rest| rest.split('"').next()),
            );
            for text in copy.iter().map(|text| text.replace("Apache-2.0", "Apache")) {
                let words: Vec<String> = text.split(|c: char| !c.is_alphanumeric()).map(str::to_lowercase).collect();
                assert!(
                    !text.chars().any(|c| c.is_ascii_digit())
                        && !words.iter().any(|word| NUMBERS.contains(&word.as_str())),
                    "{file}: a typed count goes stale as products are added: {text}"
                );
            }
        }
    }

    #[test]
    fn the_install_panes_share_one_structure_and_name_no_ide() {
        let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("../deploy/releases/site");
        let html = std::fs::read_to_string(site.join("index.html")).unwrap();
        let install = html.split("id=\"install\"").nth(1).and_then(|rest| rest.split("id=\"source\"").next()).unwrap();
        for (_, name, _) in crate::release::IDES {
            assert!(
                !install.contains(name),
                "the install block lists every IDE from the release list, never one by name: {name}"
            );
        }
        let panes: Vec<Vec<&str>> = install
            .split("<section class=\"pane\"")
            .skip(1)
            .map(|pane| pane.split("data-block=\"").skip(1).filter_map(|rest| rest.split('"').next()).collect())
            .collect();
        assert_eq!(panes.len(), 3, "macOS, Linux and Windows");
        assert!(panes[0].len() >= 5, "{:?}", panes[0]);
        assert!(panes.iter().all(|pane| pane == &panes[0]), "the panes keep one sequence of blocks: {panes:?}");
    }

    #[test]
    fn the_linux_pane_lists_the_downloads_and_hashes_the_build_writes() {
        let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("../deploy/releases/site");
        let html = std::fs::read_to_string(site.join("index.html")).unwrap();
        let sums = crate::linux_packages::sums_name("gogarden", "26.11.9");
        assert_eq!(sums, "gogarden-26.11.9-linux-x86_64.sha256");
        assert!(html.contains("\"-linux-x86_64.sha256\""), "the pane reads the build's list of SHA-256s");
        for name in [
            "gogarden_26.11.9_amd64.deb".to_owned(),
            crate::linux_packages::rpm_name("gogarden", "26.11.9"),
            crate::linux_packages::pacman_name("gogarden", "26.11.9"),
            "gogarden-26.11.9-linux-x86_64.tar.gz".to_owned(),
        ] {
            let suffix = [".deb", ".rpm", ".pkg.tar.zst", ".tar.gz"].into_iter().find(|suffix| name.ends_with(suffix));
            let suffix = suffix.unwrap_or_else(|| panic!("{name}"));
            assert!(html.contains(&format!("[\"{suffix}\", \"{suffix}\"]")), "a label for {name}");
        }
        for command in ["sudo apt install ./", "sudo dnf install ./", "sudo pacman -U ./", "--allow-unsigned-rpm"] {
            assert!(html.contains(command), "{command}");
        }
    }

    #[test]
    fn every_pane_may_show_a_preview_download_from_the_data_file_and_none_is_typed_in() {
        let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("../deploy/releases/site");
        let html = std::fs::read_to_string(site.join("index.html")).unwrap();
        for pane in ["macos", "linux", "windows"] {
            assert!(
                html.contains(&format!(
                    "<p class=\"meta preview\" data-block=\"preview\" id=\"preview-{pane}\" hidden></p>"
                )),
                "{pane}: an empty, hidden preview block that only the data file fills"
            );
        }
        assert!(html.contains("fetch(\"/previews.json\""));
        assert!(!html.contains(".msi"), "the page names no installer of its own");
        let data: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(site.join("previews.json")).unwrap()).unwrap();
        for entry in data["previews"].as_array().unwrap() {
            assert_eq!(crate::msi::preview_problem(entry), None, "{entry}");
        }
    }

    #[test]
    fn a_preview_entry_is_checked() {
        let good = serde_json::json!({
            "product": "toolbox", "platform": "windows-x86_64", "version": "0.3.18",
            "tag": "toolbox-windows-preview-0.3.18", "label": "Installer (preview, unsigned)",
            "file": "Zen-Toolbox-0.3.18-windows-x86_64.msi",
            "url": "https://github.com/ifZenElse-team/zen-ide/releases/download/toolbox-windows-preview-0.3.18/Zen-Toolbox-0.3.18-windows-x86_64.msi",
            "sha256": "f30ef0c74e2a986126539c5780be93ac24e8136eaf723b1937b26272703ae173",
            "note": "It installs for your user."
        });
        assert_eq!(crate::msi::preview_problem(&good), None);
        for (field, value) in [
            ("url", "https://example.com/Zen-Toolbox-0.3.18-windows-x86_64.msi"),
            ("tag", "v0.3.18"),
            ("label", "Installer"),
            ("sha256", "abc"),
            ("product", "gogarden"),
        ] {
            let mut bad = good.clone();
            bad[field] = serde_json::Value::from(value);
            assert!(crate::msi::preview_problem(&bad).is_some(), "{field}");
        }
    }

    #[test]
    fn the_build_page_lists_every_released_ide_with_its_package_and_program() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let page = std::fs::read_to_string(root.join("docs/building.md")).unwrap();
        for (id, name, folder) in crate::release::IDES {
            let manifest = std::fs::read_to_string(root.join("apps").join(folder).join("Cargo.toml")).unwrap();
            assert!(manifest.contains(&format!("name = \"{folder}\"")), "apps/{folder} is the package {folder}");
            assert!(manifest.contains(&format!("name = \"{id}\"")), "apps/{folder} builds the program {id}");
            let row = format!(
                "| {name} | `{folder}` | `{id}` | `cargo run -p {folder}` | `cargo xtask release-build {id} 0.0.0 --trial` |"
            );
            assert!(page.contains(&row), "docs/building.md: {row}");
        }
        let rows = page.lines().filter(|line| line.contains("| `cargo run -p ")).count();
        assert_eq!(rows, crate::release::IDES.len() + 2, "the IDEs, Zen Toolbox and Zen CLI, nothing else");
    }

    fn assert_links(html: &str, file: &str) -> usize {
        let mut outside = 0;
        for tag in html.split("<a ").skip(1) {
            let (open, rest) = tag.split_once('>').unwrap_or_default();
            let Some(href) = open.split("href=\"").nth(1).and_then(|rest| rest.split('"').next()) else { continue };
            if href.contains('\'') {
                continue;
            }
            if is_external(href) {
                outside += 1;
                assert!(open.contains("target=\"_blank\""), "{file}: {href} opens in a new tab");
                assert!(open.contains("rel=\"noopener"), "{file}: {href} has rel noopener");
                let text = rest.split("</a>").next().unwrap_or_default();
                assert!(text.contains("(opens in a new tab)"), "{file}: {href} says so to a screen reader");
            } else {
                assert!(!open.contains("target="), "{file}: {href} is on this site and stays in the tab");
            }
        }
        outside
    }

    #[test]
    fn links_to_other_sites_open_in_a_new_tab_and_say_so() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let site = root.join("deploy/releases/site");
        for file in ["index.html", "changelog.html", "privacy/index.html"] {
            let html = std::fs::read_to_string(site.join(file)).unwrap();
            assert!(assert_links(&html, file) > 0, "{file}: the GitHub links at least");
        }
        let pages = read_guide(&root.join("docs/guide")).unwrap();
        let kotlin = pages.iter().position(|page| page.slug == "kotlin").unwrap();
        let chapter = layout(&pages, Some(kotlin), &pages[kotlin].body);
        assert!(assert_links(&chapter, "docs/kotlin.html") > 3, "the chapter's own links to other sites");
        let one = page("x".to_owned(), "# X\n\n[here](https://ide.ifzenelse.space/privacy/), [there](https://example.com/a?b#c) and [near](other.html).\n").unwrap();
        assert_eq!(assert_links(&one.body, "a page"), 1);
        let changelog = std::fs::read_to_string(site.join("changelog.html")).unwrap();
        let script = changelog.split("<script>").last().unwrap_or_default();
        assert_eq!(
            script.matches("<a href=").count(),
            4,
            "two in the helper for the notes' links, two to anchors of this page"
        );
        assert_eq!(script.matches("target=\"_blank\" rel=\"noopener noreferrer\"").count(), 1);
        assert!(script.contains("function (_, text, href) { return link(href, text); }"));
    }

    #[test]
    fn a_chapter_uses_the_shared_stylesheet_and_links_its_neighbours() {
        let pages = [sample("one", "One"), sample("two", "Two"), sample("three", "Three")];
        let html = layout(&pages, Some(1), "<h1>Two</h1>");
        assert!(html.contains("<link rel=\"stylesheet\" href=\"../site.css\">"));
        assert!(!html.contains("<style") && !html.contains("@font-face") && !html.contains("/fonts/"));
        assert!(html.contains("<a href=\"two.html\" aria-current=\"page\">Two</a>"));
        assert!(html.contains("href=\"one.html\" rel=\"prev\"") && html.contains("href=\"three.html\" rel=\"next\""));
        assert!(html.contains("<a class=\"skip\" href=\"#main\">") && html.contains("<main id=\"main\""));
        assert!(html.contains(NOTICE));
        assert!(html.contains("<script src=\"../site.js\" defer></script>"));
        assert_theme_choice(&html, "a chapter");
        let first = layout(&pages, Some(0), "");
        assert!(!first.contains("rel=\"prev\"") && first.contains("rel=\"next\""));
        assert!(!layout(&pages, None, "").contains("class=\"pager\""));
    }

    #[test]
    fn the_website_pages_share_one_stylesheet_and_load_nothing_from_another_host() {
        let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("../deploy/releases/site");
        assert!(site.join("site.css").is_file());
        for (file, stylesheet) in
            [("index.html", "site.css"), ("changelog.html", "site.css"), ("privacy/index.html", "../site.css")]
        {
            let html = std::fs::read_to_string(site.join(file)).unwrap();
            assert!(html.contains(&format!("<link rel=\"stylesheet\" href=\"{stylesheet}\">")), "{file}");
            assert!(!html.contains("<style") && !html.contains("@font-face") && !html.contains("/fonts/"), "{file}");
            assert!(!html.contains("src=\"http") && !html.contains("<link rel=\"stylesheet\" href=\"http"), "{file}");
            let script = stylesheet.replace("site.css", "site.js");
            for source in html.split("<script src=\"").skip(1).filter_map(|rest| rest.split('"').next()) {
                assert_eq!(source, script, "{file}: only the site's own script");
            }
            assert_theme_choice(&html, file);
            assert!(html.contains("<a class=\"skip\" href=\"#main\">") && html.contains("id=\"main\""), "{file}");
            assert!(html.contains(NOTICE), "{file}: the independence notice");
        }
        assert!(site.join("site.js").is_file());
        let css = std::fs::read_to_string(site.join("site.css")).unwrap();
        assert!(!css.contains("url(") && !css.contains("@import") && !css.contains("@font-face"));
    }

    #[test]
    fn the_guide_builds() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let pages = read_guide(&root.join("docs/guide")).unwrap();
        assert!(pages.iter().any(|page| page.slug == "getting-started"));
        let slugs: Vec<String> = pages.iter().map(|page| format!("{}.html", page.slug)).collect();
        for page in &pages {
            for link in page.body.split("href=\"").skip(1).filter_map(|rest| rest.split('"').next()) {
                if !link.contains("://") && link.ends_with(".html") {
                    assert!(
                        slugs.contains(&link.to_owned()) || link == "keyboard-shortcuts.html",
                        "{}: {link}",
                        page.slug
                    );
                }
            }
        }
    }
}
