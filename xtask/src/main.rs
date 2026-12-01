#![allow(clippy::print_stdout, clippy::print_stderr, reason = "a command-line tool reports to the terminal")]

use std::process::ExitCode;

mod adr;
mod archive;
mod bench;
mod calendar;
mod changelog;
mod ci;
mod ci_host;
mod comments;
mod cross;
mod deb;
mod dev;
mod gate_memo;
mod i18n;
mod icon;
mod layers;
mod legal;
mod linux;
mod linux_check;
mod linux_packages;
mod mascot;
mod msi;
mod native;
mod notices;
mod pacman;
mod pe;
mod release;
mod release_ci;
mod release_flow;
mod release_parts;
mod rpm;
mod site;
mod site_publish;
mod spelling;
mod unreleased;
mod windows;
mod windows_start;

const TASKS: &[(&str, &str)] = &[
    (
        "ci",
        "Run the full quality gate: format, clippy, test, layers, comments, legal, i18n, changelog, deny, wasm; a clean tree that passed is not run again (--force runs it)",
    ),
    (
        "changelog",
        "Check the changelogs (changelog/README.md); --json <file> writes them for the website; gather <YY.M.N> [--toolbox <version>] moves changelog/unreleased/ into a release",
    ),
    (
        "adr",
        "The decision records (ADR-0188): adr [check] checks their numbers, adr next names the next free number, adr list prints the index",
    ),
    ("layers", "Check the layering rules (docs/adr/0014-refined-layer-model.md)"),
    ("comments", "Check that Rust sources have no comments (docs/adr/0194-comments.md)"),
    (
        "legal",
        "Check this change against the clean-room rules (docs/adr/0280-clean-room-process.md): other products' names, images, secrets, sign-offs; --all lists the whole tree's findings",
    ),
    (
        "i18n",
        "Check that every translation matches the English messages and that code asks only for messages that exist (docs/adr/0024-localisation.md)",
    ),
    ("dev-server", "Run a local release server with test releases (docs/release-manifest.md)"),
    ("dev-publish", "Publish a test release to the local server: dev-publish <product> <version>"),
    ("icon-import", "Import a product icon exported from Figma: icon-import <export.svg> <product-id>"),
    ("release-toolbox", "Build, publish and package Zen Toolbox for macOS: release-toolbox <version> [notes]"),
    (
        "release",
        "Build and publish for macOS: release ides <YY.M.N> [--allow-version] (every IDE, ADR-0146); release toolbox <version>; release plugin <id> <version>",
    ),
    ("release-version", "Print the IDEs' next calendar version, YY.M.N (ADR-0146)"),
    (
        "release-build",
        "Build a release without secrets into a folder with build.json (ADR-0142): release-build ides <YY.M.N> [--allow-version] | toolbox <version> | plugin <id> <version>, [--out <dir>]; <ide|toolbox> <version> --trial builds one product without the release checks, never published",
    ),
    (
        "release-publish",
        "Verify, sign and publish a build on a maintainer's machine (the fallback, ADR-0171): release-publish (--from <dir> | --run <GitHub run id> | --pipeline <id> | --job <id>) [--dry-run] [--stage <name>]",
    ),
    (
        "release-ci",
        "The release from the branch `release` at the calendar's next version (ADR-0300, ADR-0301): release-ci plan | matrix | gate | part | join | stage | verify | notes | live [v<YY.M.N>]; matrix, gate, part and join build it in several jobs, stage signs and stages it, live makes it public, notes writes the GitHub release's text; plan, matrix, part and join take --dry-run; credentials checks the key and the token",
    ),
    (
        "site-ci",
        "Publish only the website, without a release (ADR-0303): site-ci build | stage | live; build assembles the website of this commit of main as a release does, stage uploads it into a stage of its own and checks every file, live makes that stage live; never with the signing key",
    ),
    (
        "release-notes-sync",
        "Make the published release notes match changelog/<product>.md (run locally by the owner): release-notes-sync <product>",
    ),
    (
        "release-linux",
        "Build a release for Linux in Docker and publish it, on request: release-linux <product> <version>",
    ),
    (
        "linux-packages",
        "Install, start and remove a Linux build's packages in containers of their distributions (ADR-0307): linux-packages check <folder with build.json> [--shots <folder>]",
    ),
    ("bench-editor", "Measure typing and scrolling frame times on 1k/10k/100k-line Go files (docs/performance.md)"),
    (
        "release-windows",
        "Build a release for Windows in Docker and publish it, on request: release-windows <product> <version>",
    ),
    (
        "bundle-plugins",
        "Lay out an IDE's bundled plug-ins for ZEN_BUNDLED_PLUGINS (development builds): bundle-plugins <product> <folder>",
    ),
    (
        "mascot",
        "Write a contact sheet of a Kozō variant's frames for review (ADR-0125): mascot --sheet <variant> <folder>",
    ),
    ("site-docs", "Build the website's documentation from docs/guide and the keymap: site-docs [<folder>]"),
    (
        "spelling-dictionary",
        "Encode the bundled English dictionary from Webster's Second (ADR-0113): spelling-dictionary [<web2 file>]",
    ),
    (
        "notices",
        "Third-party licence notices (docs/licences.md): notices checks every shipped crate has a licence text; notices <product> [<target>] <file> writes them",
    ),
    (
        "windows-installer",
        "Zen Toolbox's installer for Windows, on Windows (ADR-0304): windows-installer build [--version <v>] [--out <dir>] builds and packs it; windows-installer check <msi> installs, starts and removes it",
    ),
    ("help", "Print this list of tasks"),
];

fn main() -> ExitCode {
    let task = std::env::args().nth(1);
    match task.as_deref() {
        None | Some("help" | "--help" | "-h") => {
            print_help();
            ExitCode::SUCCESS
        }
        Some("ci") => report(gate_memo::command(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("release-notes-sync") => report(release::notes_sync(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("release-linux") => report(linux::release_command(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("linux-packages") => report(linux_check::command(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("release-windows") => report(windows::release(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("bundle-plugins") => report(release::bundle_command(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("mascot") => report(mascot::run(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("site-docs") => report(site::run(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("bench-editor") => report(bench::run()),
        Some("windows-installer") => report(msi::command(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("spelling-dictionary") => report(spelling::run(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("notices") => report(notices::command(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("layers") => report(layers::run()),
        Some("comments") => report(comments::run()),
        Some("legal") => report(legal::run(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("changelog") => report(changelog::run(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("adr") => report(adr::run(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("i18n") => report(i18n::run()),
        Some("dev-server") => report(dev::server()),
        Some("icon-import") => report(icon::import(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("release") => report(release::ide(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("release-version") => report(release::next_version()),
        Some("release-toolbox") => report(release::toolbox(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("release-build") => report(release_flow::build_command(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("release-publish") => report(release_flow::publish_command(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("release-ci") => report(release_ci::command(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("site-ci") => report(site_publish::command(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some("dev-publish") => report(dev::publish_command(&std::env::args().skip(2).collect::<Vec<_>>())),
        Some(unknown) => {
            eprintln!("error: unknown task `{unknown}`\n");
            print_help();
            ExitCode::FAILURE
        }
    }
}

fn report(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn print_help() {
    println!("Usage: cargo xtask <task>\n\nTasks:");
    for (name, description) in TASKS {
        println!("  {name:<16} {description}");
    }
}
