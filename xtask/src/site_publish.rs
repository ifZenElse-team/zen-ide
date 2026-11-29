use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::ci_host::{Ci, Host, SITE_BRANCH};
use crate::release::run;

pub(crate) const ENVIRONMENT: &str = "site";

pub(crate) const RECORD: &str = "site.json";

const BUILD_DIR: &str = "site-build";

const BUILD_FILE: &str = "site-build/site-build.json";

const STAGE_FILE: &str = "site-stage.json";

const VERIFY_DIR: &str = "site-verify";

const SCHEMA: u32 = 1;

pub(crate) const COMMANDS: [&str; 2] = ["stage-site", "release-site"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SiteRecord {
    pub(crate) schema: u32,
    pub(crate) commit: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SiteFile {
    pub(crate) path: String,
    pub(crate) size: u64,
    pub(crate) sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SiteBuild {
    pub(crate) schema: u32,
    pub(crate) commit: String,
    pub(crate) files: Vec<SiteFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SiteStage {
    pub(crate) schema: u32,
    pub(crate) commit: String,
    pub(crate) stage: String,
    pub(crate) server: String,
    pub(crate) preview: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Order {
    Unrecorded,
    Same,
    Newer,
    Older,
    Unrelated,
}

pub(crate) fn order(live: Option<&str>, this: &str, is_ancestor: impl Fn(&str, &str) -> Option<bool>) -> Order {
    let Some(live) = live else { return Order::Unrecorded };
    if live == this {
        return Order::Same;
    }
    match (is_ancestor(live, this), is_ancestor(this, live)) {
        (Some(true), _) => Order::Newer,
        (_, Some(true)) => Order::Older,
        _ => Order::Unrelated,
    }
}

pub(crate) fn order_problem(order: Order, live: Option<&str>, this: &str) -> Option<String> {
    let live = live.unwrap_or("unrecorded");
    match order {
        Order::Unrecorded | Order::Same | Order::Newer => None,
        Order::Older => Some(format!(
            "the live website is of commit {live}, newer than this one ({this}): publishing it would roll the \
             website back (ADR-0303). To go back, revert the change on main and publish main again"
        )),
        Order::Unrelated => Some(format!(
            "cannot tell whether the live website (commit {live}) is older than this one ({this}): neither is an \
             ancestor of the other in this checkout (fetch the whole history of main) (ADR-0303)"
        )),
    }
}

fn is_ancestor(older: &str, newer: &str) -> Option<bool> {
    let status = Command::new("git").args(["merge-base", "--is-ancestor", older, newer]).status().ok()?;
    match status.code() {
        Some(0) => Some(true),
        Some(1) => Some(false),
        _ => None,
    }
}

pub(crate) fn parse_record(bytes: &[u8]) -> Result<SiteRecord, String> {
    let record: SiteRecord =
        serde_json::from_slice(bytes).map_err(|error| format!("{RECORD} is not a website's record: {error}"))?;
    let hex = record.commit.len() == 40 && record.commit.chars().all(|c| c.is_ascii_hexdigit());
    if record.schema != SCHEMA || !hex {
        return Err(format!("{RECORD} names no commit (schema {}, commit `{}`)", record.schema, record.commit));
    }
    Ok(record)
}

pub(crate) fn record_site(out: &Path) -> Result<String, String> {
    let output = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .map_err(|error| format!("cannot run git to record the website's commit: {error}"))?;
    let commit = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let record = SiteRecord { schema: SCHEMA, commit };
    let bytes = serde_json::to_vec_pretty(&record).map_err(|error| error.to_string())?;
    parse_record(&bytes).map_err(|problem| format!("the website records the commit it is built from: {problem}"))?;
    let path = out.join(RECORD);
    std::fs::write(&path, bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(record.commit)
}

pub(crate) fn read_record(site: &Path) -> Result<String, String> {
    let path = site.join(RECORD);
    let bytes = std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    parse_record(&bytes).map(|record| record.commit)
}

pub(crate) fn live_url(server: &str) -> String {
    format!("{}/releases/staged-site/current/{RECORD}", server.trim_end_matches('/'))
}

pub(crate) fn live_commit(server: &str) -> Result<Option<String>, String> {
    match crate::release_ci::fetch(&live_url(server))? {
        Some(bytes) => parse_record(&bytes)
            .map(|record| Some(record.commit))
            .map_err(|problem| format!("the live website's {problem}; nothing was staged or made live")),
        None => Ok(None),
    }
}

pub(crate) fn live_order(server: &str, this: &str) -> Result<(Order, Option<String>), String> {
    let live = live_commit(server)?;
    Ok((order(live.as_deref(), this, is_ancestor), live))
}

pub(crate) fn only_main_problem(
    environment: &serde_json::Value,
    policies: Option<&serde_json::Value>,
) -> Option<String> {
    let policy = &environment["deployment_branch_policy"];
    let entries: Vec<&serde_json::Value> =
        policies.and_then(|policies| policies["branch_policies"].as_array()).into_iter().flatten().collect();
    let only_main = policy["custom_branch_policies"] == true
        && !entries.is_empty()
        && entries.iter().all(|entry| {
            entry["type"].as_str().unwrap_or("branch") == "branch" && entry["name"].as_str() == Some(SITE_BRANCH)
        });
    (!only_main).then(|| {
        format!(
            "the environment `{ENVIRONMENT}` must allow the branch `{SITE_BRANCH}` and nothing else (Settings, \
             Environments, {ENVIRONMENT}, Deployment branches and tags: Selected, `{SITE_BRANCH}`; docs/releasing.md)"
        )
    })
}

pub(crate) fn running_release_problem(runs: &serde_json::Value) -> Option<String> {
    let running: Vec<String> = runs["workflow_runs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|run| run["status"].as_str() != Some("completed"))
        .map(|run| format!("{} ({})", run["id"], run["status"].as_str().unwrap_or("unknown")))
        .collect();
    (!running.is_empty()).then(|| {
        format!(
            "a release is running (the workflow Release, run {}): it brings the website of its own commit, so the \
             website is published after it ends (ADR-0303); nothing was staged or made live",
            running.join(", ")
        )
    })
}

fn gh_json(path: &str) -> Result<serde_json::Value, String> {
    let repository = std::env::var("GITHUB_REPOSITORY").map_err(|_| "GITHUB_REPOSITORY is not set".to_owned())?;
    let output = Command::new("gh")
        .args(["api", &format!("repos/{repository}/{path}")])
        .output()
        .map_err(|error| format!("cannot run gh: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "GitHub did not answer repos/{repository}/{path} ({}): the job needs `actions: read` and GH_TOKEN",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    serde_json::from_slice(&output.stdout).map_err(|error| format!("{path}: {error}"))
}

fn no_release_running(ci: &Ci) -> Result<(), String> {
    if ci.host != Host::Github {
        return Ok(());
    }
    let runs = gh_json("actions/workflows/release.yml/runs?per_page=30")?;
    running_release_problem(&runs).map_or(Ok(()), Err)
}

fn git(args: &[&str]) -> Option<(bool, String)> {
    let output = Command::new("git").args(args).output().ok()?;
    Some((output.status.success(), String::from_utf8_lossy(&output.stdout).trim().to_owned()))
}

pub(crate) fn source_problem(head: &str, dirty: bool, on_main: bool, run_commit: Option<&str>) -> Option<String> {
    if dirty {
        return Some("there are uncommitted changes; a website is published only from a commit".to_owned());
    }
    if !on_main {
        return Some(format!("commit {head} is not on origin/{SITE_BRANCH}: a website is published only from it"));
    }
    match run_commit {
        Some(commit) if commit != head => {
            Some(format!("this checkout is of commit {head}, the run was started for {commit}"))
        }
        _ => None,
    }
}

fn check_source(ci: &Ci) -> Result<String, String> {
    let head = git(&["rev-parse", "HEAD"]).map(|(_, head)| head).unwrap_or_default();
    let dirty = git(&["status", "--porcelain", "--untracked-files=no"]).is_none_or(|(_, changes)| !changes.is_empty());
    let _ = git(&["fetch", "--quiet", "origin", SITE_BRANCH]);
    let on_main =
        git(&["merge-base", "--is-ancestor", "HEAD", &format!("origin/{SITE_BRANCH}")]).is_some_and(|(ok, _)| ok);
    let run_commit = if ci.host == Host::Github { Some(ci.commit().unwrap_or_default()) } else { None };
    match source_problem(&head, dirty, on_main, run_commit) {
        Some(problem) => Err(format!("{problem}; nothing was built, staged or made live")),
        None => Ok(head),
    }
}

pub(crate) fn stage_name(commit: &str, run: Option<&str>, attempt: Option<&str>) -> String {
    let short: String = commit.chars().filter(char::is_ascii_hexdigit).take(12).collect();
    fn digits(value: Option<&str>) -> Option<&str> {
        value.filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()))
    }
    match (digits(run), digits(attempt)) {
        (Some(run), attempt) => format!("site-{short}-p{run}-{}", attempt.unwrap_or("1")),
        (None, _) => {
            let seconds =
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_secs());
            format!("site-{short}-local-{seconds}")
        }
    }
}

struct Secrets {
    server: String,
    token: String,
}

pub(crate) fn key_problem(key: Option<&str>) -> Option<String> {
    key.filter(|key| !key.trim().is_empty()).map(|_| {
        format!(
            "ZEN_PUBLISHER_KEY is set: a website's publish never holds the signing key (ADR-0303); remove it from the \
             environment `{ENVIRONMENT}` (or from this shell); nothing was staged or made live"
        )
    })
}

fn secrets(ci: &Ci) -> Result<Secrets, String> {
    if let Some(problem) = ci.site_problem() {
        return Err(problem);
    }
    if let Some(problem) = key_problem(std::env::var("ZEN_PUBLISHER_KEY").ok().as_deref()) {
        return Err(problem);
    }
    if ci.host == Host::Github {
        let env = |name: &str| {
            std::env::var(name).ok().filter(|value| !value.trim().is_empty()).ok_or_else(|| {
                format!("{name} is not set: GitHub gives it only to the jobs of the environment `{ENVIRONMENT}`")
            })
        };
        return Ok(Secrets { server: env("ZEN_RELEASES_SERVER")?, token: env("ZEN_RELEASES_TOKEN")? });
    }
    let (server, token) = crate::release::release_settings()?;
    Ok(Secrets { server, token })
}

fn summary(text: &str) {
    println!("{text}");
    if let Ok(path) = std::env::var("GITHUB_STEP_SUMMARY") {
        let written = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
            .and_then(|mut file| std::io::Write::write_all(&mut file, format!("{text}\n").as_bytes()));
        if let Err(error) = written {
            println!("(the job summary was not written: {error})");
        }
    }
}

pub(crate) fn command(args: &[String]) -> Result<(), String> {
    let ci = Ci::from_environment();
    match args {
        [step] if step == "build" => build(&ci),
        [step] if step == "stage" => stage(&ci).map(|_| ()),
        [step] if step == "live" => live(&ci),
        _ => Err("usage: cargo xtask site-ci (build | stage | live): build assembles the website of this commit as \
                  a release does; stage uploads it into a stage of its own and checks every staged file; live makes \
                  that stage live, staging it first when no stage record is here (ADR-0303)"
            .to_owned()),
    }
}

fn files_of(root: &Path, dir: &Path, files: &mut Vec<SiteFile>) -> Result<(), String> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|error| format!("{}: {error}", dir.display()))?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    for path in entries {
        if path.file_name().is_some_and(|name| name.to_string_lossy().starts_with('.')) {
            continue;
        }
        if path.is_dir() {
            files_of(root, &path, files)?;
            continue;
        }
        let relative = path.strip_prefix(root).map_err(|error| error.to_string())?;
        let relative =
            relative.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
        let size = std::fs::metadata(&path).map_err(|error| error.to_string())?.len();
        files.push(SiteFile { path: relative, size, sha256: crate::release_flow::sha256(&path)? });
    }
    Ok(())
}

fn build(ci: &Ci) -> Result<(), String> {
    if let Some(problem) = ci.site_problem() {
        return Err(problem);
    }
    let commit = check_source(ci)?;
    if ci.host == Host::Github {
        let (environment, policies) = crate::release_parts::github_environment(ENVIRONMENT)?;
        let problem = crate::release_parts::environment_problem_of(
            ENVIRONMENT,
            &environment,
            policies.as_ref(),
            "branch",
            SITE_BRANCH,
        )
        .or_else(|| only_main_problem(&environment, policies.as_ref()));
        if let Some(problem) = problem {
            return Err(format!("{problem}; nothing was built"));
        }
        no_release_running(ci)?;
    }
    let site = Path::new(BUILD_DIR).join("site");
    println!("==> The website of {commit}, as a release assembles it");
    crate::release_ci::website(&site)?;
    let recorded = read_record(&site)?;
    if recorded != commit {
        return Err(format!("the website records commit {recorded}, this checkout is {commit}"));
    }
    let mut files = Vec::new();
    files_of(&site, &site, &mut files)?;
    if !files.iter().any(|file| file.path == "index.html") {
        return Err("the website has no index.html".to_owned());
    }
    let record = SiteBuild { schema: SCHEMA, commit: commit.clone(), files };
    std::fs::write(BUILD_FILE, serde_json::to_vec_pretty(&record).map_err(|error| error.to_string())?)
        .map_err(|error| format!("{BUILD_FILE}: {error}"))?;
    summary(&format!(
        "### The website of {commit}\n\n{} files, built as a release builds them; nothing is uploaded yet. To look at \
         it before approving, download the artefact `site` of this run and open `site/index.html`. The job `live` \
         asks for the approval of the environment `{ENVIRONMENT}`.",
        record.files.len()
    ));
    Ok(())
}

fn built(head: &str) -> Result<SiteBuild, String> {
    let bytes = std::fs::read(BUILD_FILE).map_err(|error| format!("{BUILD_FILE}: {error}; the job build leaves it"))?;
    let record: SiteBuild = serde_json::from_slice(&bytes).map_err(|error| format!("{BUILD_FILE}: {error}"))?;
    if record.schema != SCHEMA || record.commit != head {
        return Err(format!("{BUILD_FILE} is the website of commit {}, this checkout is {head}", record.commit));
    }
    Ok(record)
}

pub(crate) fn staged_file_problem(file: &SiteFile, size: u64, sha256: &str) -> Option<String> {
    (size != file.size || !sha256.eq_ignore_ascii_case(&file.sha256)).then(|| {
        format!(
            "{}: the stage serves {size} bytes with SHA-256 {sha256}, the build has {} bytes with {}; nothing is live",
            file.path, file.size, file.sha256
        )
    })
}

fn check_staged(record: &SiteBuild, server: &str, stage: &str) -> Result<(), String> {
    let dir = std::path::absolute(VERIFY_DIR).map_err(|error| error.to_string())?;
    crate::release_flow::clean_out(&dir)?;
    for (at, file) in record.files.iter().enumerate() {
        let url = format!("{}/releases/staged-site/{stage}/{}", server.trim_end_matches('/'), file.path);
        let local = dir.join(format!("{at}"));
        run(Command::new("curl").args(["-fsSL", "--retry", "3", "-o"]).arg(&local).arg(&url), "curl")?;
        let size = std::fs::metadata(&local).map_err(|error| error.to_string())?.len();
        if let Some(problem) = staged_file_problem(file, size, &crate::release_flow::sha256(&local)?) {
            return Err(problem);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

fn checked_order(server: &str, commit: &str) -> Result<Option<String>, String> {
    let (order, live) = live_order(server, commit)?;
    if let Some(problem) = order_problem(order, live.as_deref(), commit) {
        return Err(format!("{problem}; nothing was staged or made live"));
    }
    if order == Order::Same {
        println!("The live website is of this commit already; it is published again.");
    }
    Ok(live)
}

fn zen_releases(secrets: &Secrets, step: &str, stage: &str, dir: Option<&Path>) -> Result<(), String> {
    if !COMMANDS.contains(&step) {
        return Err(format!("`zen-releases {step}` is not a step of a website's publish"));
    }
    let mut command = Command::new(crate::release_flow::zen_releases()?);
    command
        .args([step, "--server", &secrets.server, "--stage", stage])
        .env("ZEN_RELEASES_TOKEN", &secrets.token)
        .env_remove("ZEN_PUBLISHER_KEY");
    if let Some(dir) = dir {
        command.arg(dir);
    }
    run(&mut command, &format!("zen-releases {step}"))
}

fn stage(ci: &Ci) -> Result<SiteStage, String> {
    let secrets = secrets(ci)?;
    let head = check_source(ci)?;
    let record = built(&head)?;
    no_release_running(ci)?;
    checked_order(&secrets.server, &record.commit)?;
    let attempt = std::env::var("GITHUB_RUN_ATTEMPT").ok();
    let stage = stage_name(&record.commit, ci.run(), attempt.as_deref());
    let site = Path::new(BUILD_DIR).join("site");
    println!("==> Staging the website of {} as {stage}", record.commit);
    zen_releases(&secrets, "stage-site", &stage, Some(&site))?;
    check_staged(&record, &secrets.server, &stage)?;
    let server = secrets.server.trim_end_matches('/').to_owned();
    let staged = SiteStage {
        schema: SCHEMA,
        commit: record.commit.clone(),
        preview: format!("{server}/releases/staged-site/{stage}/index.html"),
        stage,
        server,
    };
    std::fs::write(STAGE_FILE, serde_json::to_vec_pretty(&staged).map_err(|error| error.to_string())?)
        .map_err(|error| format!("{STAGE_FILE}: {error}"))?;
    summary(&format!(
        "### The website of {} is staged as `{}`\n\nEvery one of its {} files is served by the stage with the size \
         and SHA-256 it was built with. Nothing is live yet. The website as it will be: {}",
        staged.commit,
        staged.stage,
        record.files.len(),
        staged.preview
    ));
    Ok(staged)
}

fn live(ci: &Ci) -> Result<(), String> {
    let secrets = secrets(ci)?;
    let head = check_source(ci)?;
    let record = built(&head)?;
    let staged = match std::fs::read(STAGE_FILE) {
        Ok(bytes) => {
            let staged: SiteStage = serde_json::from_slice(&bytes).map_err(|error| format!("{STAGE_FILE}: {error}"))?;
            if staged.schema != SCHEMA || staged.commit != record.commit {
                return Err(format!(
                    "{STAGE_FILE} is the stage of commit {}, the build is {}",
                    staged.commit, record.commit
                ));
            }
            if staged.server != secrets.server.trim_end_matches('/') {
                return Err(format!("the stage is on {}, the variables name {}", staged.server, secrets.server));
            }
            check_staged(&record, &secrets.server, &staged.stage)?;
            staged
        }
        Err(_) => stage(ci)?,
    };
    no_release_running(ci)?;
    checked_order(&secrets.server, &record.commit)?;
    println!("==> Making the website of {} live ({})", record.commit, staged.stage);
    zen_releases(&secrets, "release-site", &staged.stage, None)?;
    let now = live_commit(&secrets.server)?;
    if now.as_deref() != Some(record.commit.as_str()) {
        return Err(format!(
            "the stage {} was made live, but {} names commit {}, not {}",
            staged.stage,
            live_url(&secrets.server),
            now.as_deref().unwrap_or("none"),
            record.commit
        ));
    }
    summary(&format!(
        "### The website of {} is live\n\nStage `{}`; {}/ now serves it ({} names this commit). The manifest, the \
         plug-in catalog and the changelogs were not touched. To go back, revert the change on `{SITE_BRANCH}` and \
         publish again (docs/releasing.md).",
        record.commit,
        staged.stage,
        staged.server,
        live_url(&staged.server)
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "1111111111111111111111111111111111111111";
    const B: &str = "2222222222222222222222222222222222222222";
    const C: &str = "3333333333333333333333333333333333333333";

    fn history(older: &str, newer: &str) -> Option<bool> {
        let line = [A, B];
        match (line.iter().position(|c| *c == older), line.iter().position(|c| *c == newer)) {
            (Some(o), Some(n)) => Some(o <= n),
            _ => None,
        }
    }

    #[test]
    fn a_website_older_than_the_live_one_is_never_published() {
        assert_eq!(order(None, B, history), Order::Unrecorded);
        assert_eq!(order(Some(B), B, history), Order::Same);
        assert_eq!(order(Some(A), B, history), Order::Newer);
        assert_eq!(order(Some(B), A, history), Order::Older);
        assert_eq!(order(Some(C), A, history), Order::Unrelated, "a commit this checkout does not know");
        for fine in [Order::Unrecorded, Order::Same, Order::Newer] {
            assert_eq!(order_problem(fine, Some(A), B), None);
        }
        assert!(order_problem(Order::Older, Some(B), A).unwrap().contains("roll the website back"));
        assert!(order_problem(Order::Unrelated, Some(C), A).unwrap().contains("cannot tell"));
    }

    #[test]
    fn the_website_records_the_commit_it_is_built_from() {
        let record = parse_record(format!("{{\"schema\": 1, \"commit\": \"{A}\"}}").as_bytes()).unwrap();
        assert_eq!(record.commit, A);
        for bad in [
            "{}".to_owned(),
            "<!doctype html>".to_owned(),
            format!("{{\"schema\": 2, \"commit\": \"{A}\"}}"),
            "{\"schema\": 1, \"commit\": \"c0ffee\"}".to_owned(),
            "{\"schema\": 1, \"commit\": \"\"}".to_owned(),
        ] {
            assert!(parse_record(bad.as_bytes()).is_err(), "{bad}");
        }
        let dir = tempfile::tempdir().unwrap();
        let commit = record_site(dir.path()).unwrap();
        assert_eq!(read_record(dir.path()).unwrap(), commit, "the checkout's HEAD");
        assert_eq!(live_url("https://x/"), "https://x/releases/staged-site/current/site.json");
    }

    #[test]
    fn a_website_publish_never_holds_the_signing_key_and_runs_only_its_two_steps() {
        assert_eq!(key_problem(None), None);
        assert_eq!(key_problem(Some(" ")), None);
        assert!(key_problem(Some("abcdef")).unwrap().contains("never holds the signing key"));
        assert_eq!(COMMANDS, ["stage-site", "release-site"], "no step signs, uploads an artifact or a document");
        let secrets = Secrets { server: "https://x".to_owned(), token: "t".to_owned() };
        for step in ["release-stage", "upload", "publish", "publish-changelog", "publish-plugin", "withdraw"] {
            assert!(zen_releases(&secrets, step, "site-x", None).unwrap_err().contains("not a step"), "{step}");
        }
    }

    #[test]
    fn each_publish_stages_under_a_site_name_of_its_own_attempt() {
        assert_eq!(stage_name(A, Some("9001"), Some("2")), "site-111111111111-p9001-2");
        assert_eq!(stage_name(A, Some("9001"), None), "site-111111111111-p9001-1");
        assert!(stage_name(A, None, None).starts_with("site-111111111111-local-"));
        assert!(stage_name(A, Some("../x"), Some("1")).starts_with("site-111111111111-local-"), "only digits");
        assert!(stage_name("../..", Some("1"), Some("x")).starts_with("site--p1-1"), "only hex of the commit");
    }

    #[test]
    fn a_website_is_published_only_from_a_clean_commit_of_main_the_run_was_started_for() {
        assert_eq!(source_problem(A, false, true, None), None);
        assert_eq!(source_problem(A, false, true, Some(A)), None);
        assert!(source_problem(A, true, true, None).unwrap().contains("uncommitted"));
        assert!(source_problem(A, false, false, None).unwrap().contains("not on origin/main"));
        assert!(source_problem(A, false, true, Some(B)).unwrap().contains("started for"));
        assert!(source_problem(A, false, true, Some("")).is_some(), "a run without its commit");
    }

    #[test]
    fn the_environment_site_allows_the_branch_main_and_nothing_else() {
        let custom = serde_json::json!({ "deployment_branch_policy": { "custom_branch_policies": true, "protected_branches": false } });
        let main = serde_json::json!({ "branch_policies": [{ "name": "main", "type": "branch" }] });
        assert_eq!(only_main_problem(&custom, Some(&main)), None);
        let untyped = serde_json::json!({ "branch_policies": [{ "name": "main" }] });
        assert_eq!(only_main_problem(&custom, Some(&untyped)), None);
        for policies in [
            serde_json::json!({ "branch_policies": [] }),
            serde_json::json!({ "branch_policies": [{ "name": "main" }, { "name": "release" }] }),
            serde_json::json!({ "branch_policies": [{ "name": "*" }] }),
            serde_json::json!({ "branch_policies": [{ "name": "main", "type": "tag" }] }),
        ] {
            assert!(only_main_problem(&custom, Some(&policies)).is_some(), "{policies}");
        }
        let protected = serde_json::json!({ "deployment_branch_policy": { "custom_branch_policies": false, "protected_branches": true } });
        assert!(only_main_problem(&protected, None).is_some(), "every protected branch, `release` too");
        assert!(only_main_problem(&serde_json::json!({ "deployment_branch_policy": null }), None).is_some());
    }

    #[test]
    fn the_website_waits_while_a_release_runs() {
        let done = serde_json::json!({ "workflow_runs": [{ "id": 1, "status": "completed" }] });
        assert_eq!(running_release_problem(&done), None);
        assert_eq!(running_release_problem(&serde_json::json!({ "workflow_runs": [] })), None);
        for status in ["queued", "in_progress", "waiting", "pending", "requested"] {
            let runs = serde_json::json!({ "workflow_runs": [{ "id": 1, "status": "completed" }, { "id": 7, "status": status }] });
            let problem = running_release_problem(&runs).unwrap();
            assert!(problem.contains("run 7") && problem.contains(status), "{problem}");
        }
    }

    #[test]
    fn every_staged_file_must_be_the_file_built() {
        let file = SiteFile { path: "index.html".to_owned(), size: 3, sha256: "ab".to_owned() };
        assert_eq!(staged_file_problem(&file, 3, "AB"), None);
        assert!(staged_file_problem(&file, 4, "ab").unwrap().contains("4 bytes"));
        assert!(staged_file_problem(&file, 3, "cd").unwrap().contains("nothing is live"));
    }
}
