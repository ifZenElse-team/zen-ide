# ADR-0303: The website has its own publishing path, with one approval

- **Status:** Accepted (the owner, 2026-11-29)
- **Date:** 2026-11-29
- **Extends:** [ADR-0301](0301-releases-start-from-a-release-branch.md) (releases from the branch
  `release`), [ADR-0300](0300-releases-from-github.md) and
  [ADR-0171](0171-releases-from-a-protected-tag-through-gitlab.md) (staging on the release server),
  [ADR-0302](0302-the-website-as-the-front-door.md) (the website)
- **Keeps:** everything a release does; a release still stages and makes live the website of its
  own commit, with the one exception of decision 7

## Context

The website (`https://ide.ifzenelse.space/` and the guide built from `docs/guide` by
`cargo xtask site-docs`) went live only as part of a release: the job `stage` of the workflow
Release uploads the website of the released commit into a stage on the release server, and the job
`live` makes the whole stage live, the manifest, the plug-in catalog, the changelogs and the website
(the link `site/current` in the server's data folder) at once. Since ADR-0302 the website is the
project's front door and changes more often than the IDEs are released; releasing unchanged IDEs to
move the website is wrong. The owner decided on 2026-11-29 that the website gets a path of its own
with one approval.

What the release server, as deployed, can do (read in `apps/zen-releases/src/server/stage.rs`,
which has not changed since the repository's first public commit, and checked from outside with
public reads only):

- `POST /api/v1/stage/<stage>/release` makes live exactly what the stage holds. Each of the
  manifest, the catalog and the changelogs is switched only when the stage holds it; a stage that
  holds only a website switches only `site/current`, and the live manifest, its signature, the
  catalog and the changelogs stay byte for byte as they were. A stage that holds nothing is refused.
  The test `a_website_publish_switches_only_the_website_and_leaves_every_document_as_it_was`
  (`apps/zen-releases/tests/stage.rs`) runs that code.
- A staged website is public at `/releases/staged-site/<stage>/`, and the live one at
  `/releases/staged-site/current/` too (the link). The website of every stage stays in the data
  folder after another one goes live.
- The server has one upload token. It does not tell a website's publish from a release: the token
  can stage a website, make any stage live (a release's too, which would skip that release's second
  approval), replace the live changelogs (`PUT /api/v1/changelog`, unsigned) and upload artifacts
  that no live document lists. It cannot change the manifest or the catalog without the signing key
  (both are verified against the trusted public key), nor replace an artifact the live manifest or
  catalog lists.
- The server answers no version: `/api/v1/health` says `ok`. The deployed code is recognised by its
  answers (`not staged` and `no such staged document` under `/releases/stage/`, the staged-site
  path), which are those of the code here, and by the release 26.11.11 that went live through this
  API from the workflow on 2026-11-28.

So no deployment of the server is needed for a website-only path.

## Decision

1. **The website is published on its own by the workflow Site** (`.github/workflows/site.yml`), the
   website of the commit of `main` the run is for, with one approval. It leaves the manifest, the
   plug-in catalog, the changelogs and every artifact as they are. A release still brings the
   website of its commit (decision 7). *(The owner, 2026-11-29.)*
2. **Started by hand only** (`workflow_dispatch`, on `main`). It does not start by itself when
   `deploy/releases/site/**`, `docs/guide/**` or `xtask/src/site.rs` change: the owner asked for a
   path of its own, not for automatic publishing, and a run that starts by itself only to wait for
   an approval would leave a waiting run after every change of the guide. *(Not asked yet.)*
3. **The environment `site`** allows the branch `main` and nothing else, has the owner as required
   reviewer, and holds only the release server's upload token (`ZEN_RELEASES_TOKEN`) and address
   (`ZEN_RELEASES_SERVER`), never the signing key. The environment `release` is unchanged. *(Not
   asked yet.)*
4. **One approval, before the live switch.** The job `build` (no secret, `contents: read`) runs the
   website's tests and assembles the website exactly as a release does
   (`release_ci::website`: `deploy/releases/site` and `cargo xtask site-docs`), and keeps it as the
   artefact `site`, which the owner downloads and opens before approving. The job `live`
   (environment `site`) stages it, downloads every staged file and compares its size and SHA-256
   with the build, then makes the stage live. The input `preview` adds the job `stage` before it,
   in the same environment: the owner then sees the staged website at its public address, at the
   cost of a second approval. One approval after a look at the staged website's public address is
   not possible with the deployed server: staging needs the token, and the token can also make any
   stage live, so a job without an approval must not hold it (decision 10). *(Not asked yet.)*
5. **The safety checks** (`xtask/src/ci_host.rs`, `Ci::site_problem`) give the upload token to a
   website's publish only in a run of the workflow `.github/workflows/site.yml` started by hand on
   the protected branch `main` (`GITHUB_REF` `refs/heads/main`, `GITHUB_REF_TYPE` `branch`,
   `GITHUB_REF_NAME` `main`, `GITHUB_REF_PROTECTED` `true`, `GITHUB_EVENT_NAME`
   `workflow_dispatch`, `GITHUB_WORKFLOW_REF` ending in
   `/.github/workflows/site.yml@refs/heads/main`), never in a pull request's run. The rule of the
   release secrets is not widened: `main` is still refused them. A CI of another kind is refused.
   `cargo xtask site-ci` refuses a dirty checkout, a commit not on `origin/main`, a checkout of
   another commit than the run's, a run in which `ZEN_PUBLISHER_KEY` is set, an environment `site`
   without required reviewers or allowing more than `main`, and any run while a release runs.
6. **A website's publish cannot carry anything but a website.** `xtask` runs only two steps of
   `zen-releases`, `stage-site` and `release-site`, without the signing key in their environment.
   `zen-releases release-site` makes live only a stage named `site-<...>` (no release's stage is),
   and only when the server reports that it holds a website and no manifest, catalog or changelogs
   and was not released; it checks the server's answer the same way. The server enforces that the
   manifest and the catalog verify with the trusted key and that a live artifact is never replaced;
   it enforces nothing else of decision 6 (see Context).
7. **The website never rolls back.** Every website, a release's too, carries `site.json`
   (`{"schema": 1, "commit": "<sha>"}`), the commit it was built from, read from
   `/releases/staged-site/current/site.json`. A website's publish refuses a commit older than the
   live website's (by ancestry on `main`); a release whose commit is older than the live website's
   stages no website and keeps the newer live one, and its job `live` refuses when a newer website
   went live after it was staged or when its stage still holds a website from an earlier attempt.
   When the order cannot be told (a commit not in the checkout), both refuse. A live website without
   `site.json` (every website before this change) counts as older than anything. *(Not asked yet.)*
8. **A website's publish waits for releases.** It refuses while a run of the workflow Release is not
   completed, and its jobs share the concurrency group `release-server` with the release's `stage`
   and `live`. *(Not asked yet.)*
9. **Going back** is a revert of the change on `main` and a publish of `main` again: decision 7
   keeps the history forward. The website of every earlier stage stays on the server, so in an
   emergency the owner can point `site/current` at an earlier stage's folder on the host by hand
   (docs/releasing.md). *(Not asked yet.)*
10. **One token for now.** The environment `site` holds the same upload token as `release`, because
    the server has only one. A token that can only stage a website and make live a stage that holds
    only a website would let `stage` run without an approval and put the one approval after the
    public preview; it needs a change of the server and its deployment by the owner, and is not
    part of this decision. *(Not asked yet.)*

## Consequences

- A change of the website or the guide reaches visitors when the owner runs Site and approves once;
  a release is no longer needed for it.
- Anyone who can approve the environment `site` can make any stage live with its token, and the
  workflow's code on `main` decides what it does; review of changes to `site.yml`, `site_publish.rs`
  and `zen-releases` is what keeps decision 6. The signing key stays out of reach of the website's
  path.
- The owner adds the environment `site` (docs/releasing.md, "The repository's settings").
- `site.json` is public at `https://ide.ifzenelse.space/site.json` and says which commit the live
  website is of.

## Alternatives considered

- **One job with the approval before it, and an in-job pause for the preview.** GitHub Actions has
  no pause inside a job that waits for a person; polling for a comment or a label would be a second,
  unreviewed approval mechanism.
- **`stage` without an approval in an environment of its own.** With one token that can make any
  stage live, every write-access holder could then use it without the owner.
- **Re-staging the current live manifest, catalog and changelogs together with the new website.**
  Not needed: the server switches only what a stage holds. It would also be no safer: the signed
  documents could be re-staged byte for byte without the key (the stage verifies the signature
  that is copied with them), but the changelogs are not signed and the base checks would make a
  website's publish fail whenever a release changed them meanwhile.
- **A release that always brings its own website, the docs telling to publish the website again.**
  Rolls the website back silently whenever `release` is older than the last website's publish.
- **A release that refuses when its website differs from a newer live one.** Blocks a release for a
  website that is already newer.

## Not checked

- Nothing of the workflow has run on GitHub when this is written; actionlint 1.7.12 found nothing.
- That `GITHUB_WORKFLOW_REF` of a run started by hand on `main` ends in
  `/.github/workflows/site.yml@refs/heads/main`, and that `GITHUB_REF_PROTECTED` is `true` on
  `main` through its ruleset (the GitHub documentation says so for rulesets; the release's runs of
  `release` show it).
- That the deployed server is the code here; it reports no version (Context).
- That a job of the environment `site` cannot read secrets of the environment `release` (GitHub
  documents environment secrets as given only to jobs that name the environment).
