# Deploying the release server

The release server ([ADR-0020](../../docs/adr/0020-release-server.md), format in
[docs/release-manifest.md](../../docs/release-manifest.md)) runs in Docker: the
`zen-releases` container stores releases in `/srv/zen-releases/data`, and Caddy in front of it serves
ports 80 and 443 for `ide.ifzenelse.space`.

## What Caddy serves

| Path | Served by |
|---|---|
| `/releases/*`, `/api/*` | the `zen-releases` container: the signed manifest, artifacts, health and publishing API |
| `/fonts/*` | `assets/fonts` (Inter, SIL Open Font License; `OFL-Inter.txt` is served next to it); no page of the website uses it since [ADR-0302](../../docs/adr/0302-the-website-as-the-front-door.md), it stays for old links |
| `/icons/*` | `assets/icons` (the product icons the landing page shows, `/icons/products/<id>.svg`) |
| everything else | the website a release made live (`/srv/zen-releases/data/site/current`, a link to the stage it came with, [ADR-0171](../../docs/adr/0171-releases-from-a-protected-tag-through-gitlab.md)) when there is one; else any file in [`site/`](site/): the landing page `index.html`, `site.css` (the one stylesheet of every page, the guide's too), `site.js` (the theme button in the navigation), `changelog.html` (renders `/releases/changelog.json`, published by every `cargo xtask release`), `privacy/`, `img/` (the pictures of GoGarden, snapshots of its window), `docs/` (built from [docs/guide](../../docs/guide/README.md) by `cargo xtask site-docs`, run when the server is deployed), and `install.sh` (served as `text/plain`) |

The website has no build step, no external resources, no web fonts, no cookies and no trackers
([ADR-0302](../../docs/adr/0302-the-website-as-the-front-door.md)). Every page links `site.css`
with a relative address, so that a staged website (`/releases/staged-site/<stage>/`) shows its own
styles; the website is served with `Cache-Control: public, max-age=300`, so a new stylesheet reaches
visitors within five minutes of a release. The landing page's primary action is the install command
`curl -fsSL https://ide.ifzenelse.space/install.sh | sh` (macOS on Apple silicon and Linux; the app is
not notarised yet, so Gatekeeper blocks a downloaded `.dmg`), or on Windows the Zen Toolbox zip
archive. Its script reads `/releases/manifest.json` and picks, for each download, the newest release on the
`stable` channel with an artifact for that platform. The three install panes have one structure:
Zen Toolbox first (the command; on Windows `Zen-Toolbox-<version>-windows-x86_64.zip`; Zen Toolbox's
`.dmg` as a file, on Linux its packages and archive as files), then every IDE the manifest lists, for that system: the manifest's
archive on macOS; on Linux the files `<id>-<version>-linux-x86_64.sha256` lists (the `.deb`, `.rpm`
and `.pkg.tar.zst` packages and the archive), each with its SHA-256, or the `.deb` and the archive
when a release has no such list,
`<Name>-<version>-windows-x86_64.zip` on Windows, all uploaded next to the artifacts. No IDE is named
in the HTML; a test in `xtask/src/site.rs` keeps it so. Without JavaScript the commands are shown for every system and the
download buttons are hidden. Edit `site/` to change it; the workflow Site publishes it on its own
with one approval, and the next release brings it too
([ADR-0303](../../docs/adr/0303-the-website-has-its-own-publishing-path.md),
[docs/releasing.md](../../docs/releasing.md#publishing-only-the-website)). Every website made live
carries `site.json`, the commit it was built from (`/site.json`, and
`/releases/staged-site/current/site.json` from the server itself); neither path makes an older
website live over a newer one.

## Limits and integrity

- The token is checked before a body is read. A manifest, catalog or changelog may be 32 MiB, a website
  file 64 MiB, and an artifact 4 GiB; an artifact is written to disk as it arrives.
- An artifact the live manifest or catalog lists cannot be replaced: an upload with other bytes gets
  409, the same bytes pass. An artifact that is only staged can be replaced, and releasing that stage
  then refuses it.
- Staging and releasing check every listed artifact by its SHA-256. The server keeps the hashes in
  memory while a file is unchanged, so the first staging after a restart reads every artifact once.
- A manifest or catalog is stored with its signature so that a crash between the two renames is
  finished at the next start.
- `/api/*` is refused over plain HTTP, all but `/api/v1/health`.
- `install.sh` verifies `manifest.json.sig` with the public key it carries and installs the archive
  that manifest lists, checked by its SHA-256, on a Mac as on Linux. The `.dmg` the website links to is
  not in the manifest: downloaded in a browser, it and its checksum file are covered by HTTPS only.

## Secrets

| What | Where | Leaves the publisher's machine? |
|---|---|---|
| Signing secret key | `~/.config/zen-ide/publisher.key` | Only into the protected, masked CI variable `ZEN_PUBLISHER_KEY` of the `release` environment (ADR-0171). Back it up offline; losing it means re-keying every Toolbox |
| Signing public key | `~/.config/zen-ide/publisher.pub`, compiled into Zen Toolbox, server `.env` | Yes, it is public |
| Upload token | `~/.config/zen-ide/releases.env`, server `/srv/zen-releases/.env` | To the server, and into the secret `ZEN_RELEASES_TOKEN` of the environments `release` and `site` (ADR-0303); the server has one token, which can stage and make live any stage |

Create the key and token once: `zen-releases keygen --out ~/.config/zen-ide/publisher.key` (writes
the secret key and prints the public key into `publisher.pub`), and a random token in
`releases.env` (`ZEN_RELEASES_SERVER=...` and `ZEN_RELEASES_TOKEN=...`).

## Deploy

The maintainers deploy the server; the steps and the host are theirs and are not part of this
repository. What a deployment does: build the image of this folder's `Dockerfile` from the
workspace, build the guide with `cargo xtask site-docs`, start `compose.yaml` with the server's
`.env` (the public key, the upload token and `ZEN_SITE_ADDRESS`), and check
`/api/v1/health`. Data survives redeployments. A release from the workflow needs no deployment: it
stages the website through the server's token API and the approval of its job `live` makes it live (`site/current` in the
data folder, which Caddy serves read-only at `/srv/site-live`). The workflow Site does the same with a
stage that holds only a website: the server switches only what a stage holds, so the manifest, the
catalog and the changelogs stay as they are. The website of every stage stays in `site/<stage>`; the
link `site/current` names the live one.

## Domain and HTTPS

`ZEN_SITE_ADDRESS` in the server's `.env` lists the site addresses, separated by `, `; the default
is `ide.ifzenelse.space, http://ide.ifzenelse.space`:

- `https://ide.ifzenelse.space` is the address people open in a browser; Caddy obtains and renews the
  certificate automatically.
- `http://ide.ifzenelse.space` serves the same content over plain HTTP, **without** a redirect to
  HTTPS. Listing an `http://` address explicitly is what turns Caddy's redirect off. The releases up
  to Toolbox 0.3 and GoGarden 0.20 use plain HTTP; later ones use HTTPS
  ([ADR-0040](../../docs/adr/0040-https-pure-rust-tls.md)). Keep it until no installed Toolbox or
  IDE uses it, then redirect.

Override it for a test, e.g. `ZEN_SITE_ADDRESS=:80` (plain HTTP on any host); such a test address
answers `/api/*` only for the health check, so publish to it from inside the Compose network.
