#!/bin/sh
# Installs one Linux package of a release in a container of its distribution, checks its files,
# starts the program, removes the package and checks that nothing of it is left
# (`cargo xtask linux-packages check`, ADR-0307). Run as root in a throwaway container.
#
# FORMAT  deb, rpm, pacman or archive (the update archive, unpacked and run as it is)
# FILE    the file in /check; PACKAGE, BINARY, KIND (ide or toolbox), VERSION; SHOT, a PNG to write

set -eu

: "${FORMAT:?}" "${FILE:?}" "${PACKAGE:?}" "${BINARY:?}" "${KIND:?}" "${VERSION:?}" "${SHOT:?}"

say() { printf '==> %s\n' "$*"; }
fail() { printf 'FAILED: %s\n' "$*" >&2; exit 1; }

if command -v apt-get >/dev/null 2>&1; then family=apt
elif command -v zypper >/dev/null 2>&1; then family=zypper
elif command -v dnf >/dev/null 2>&1; then family=dnf
elif command -v pacman >/dev/null 2>&1; then family=pacman
else fail "no package manager known here"; fi

WORK=/tmp/zen-check
mkdir -p "$WORK"
cp "/check/$FILE" "$WORK/$FILE"

say "Tools for a virtual display ($family)"
tools() {
  case "$family" in
    apt)
      export DEBIAN_FRONTEND=noninteractive
      # Ubuntu's own archive is sometimes out of reach for a long time; from the second attempt on
      # the packages come from its mirror next to the hosted runners. apt checks the same
      # signatures whichever mirror serves the files.
      if [ "$attempt" -gt 1 ] && grep -qs 'archive.ubuntu.com\|security.ubuntu.com' /etc/apt/sources.list; then
        sed -i -e 's|http://archive.ubuntu.com/ubuntu|http://azure.archive.ubuntu.com/ubuntu|g' \
          -e 's|http://security.ubuntu.com/ubuntu|http://azure.archive.ubuntu.com/ubuntu|g' /etc/apt/sources.list
        say "Ubuntu's packages now come from azure.archive.ubuntu.com"
      fi
      apt-get update -qq &&
        apt-get install -y -qq findutils tar gzip xvfb libgl1 libegl1 libgl1-mesa-dri libx11-6 libxkbcommon0 \
          libxkbcommon-x11-0 libxcursor1 libxi6 libxrandr2 >/dev/null ;;
    dnf)
      server=xorg-x11-server-Xvfb
      case "$(. /etc/os-release && echo " $ID ${ID_LIKE:-} ")" in
        *" rhel "*)
          # RHEL 10 and its rebuilds ship no Xvfb: the window is drawn on Xwayland under a headless
          # weston from EPEL.
          dnf install -y -q epel-release >/dev/null || return 1
          dnf config-manager --set-enabled crb >/dev/null 2>&1 || true
          server="weston xorg-x11-server-Xwayland" ;;
      esac
      dnf install -y -q findutils tar gzip $server mesa-dri-drivers mesa-libEGL mesa-libGL \
        libX11 libxkbcommon libxkbcommon-x11 libXcursor libXi libXrandr >/dev/null ;;
    zypper)
      zypper --non-interactive --quiet install findutils tar gzip xorg-x11-server-Xvfb Mesa-dri Mesa-libEGL1 \
        Mesa-libGL1 libX11-6 libxkbcommon0 libxkbcommon-x11-0 libXcursor1 libXi6 libXrandr2 >/dev/null ;;
    pacman)
      # The container image skips /usr/share/doc and other folders when it installs (NoExtract), which
      # an installed Arch Linux does not; the check installs as a system would.
      sed -i '/^NoExtract/d' /etc/pacman.conf &&
        pacman -Syu --noconfirm --needed --quiet findutils tar gzip xorg-server-xvfb mesa libx11 libxkbcommon \
          libxkbcommon-x11 libxcursor libxi libxrandr >/dev/null ;;
  esac
}
# The distribution's mirrors are the only network this check needs, and one of them not answering
# for a minute must not fail a release: the tools are asked for up to four times.
attempt=1
until tools; do
  [ "$attempt" -lt 4 ] || fail "the tools for a virtual display could not be installed in $attempt attempts"
  say "The distribution's mirror did not answer (attempt $attempt); again in $((attempt * 30)) s"
  sleep $((attempt * 30))
  attempt=$((attempt + 1))
done

leftovers() {
  find / -xdev \( -path /proc -o -path /sys -o -path /dev -o -path /check -o -path /script -o -path /out \
    -o -path /tmp \) -prune -o -name "*$PACKAGE*" -print
}
before="$(leftovers)"
[ -z "$before" ] || fail "files named after $PACKAGE before the install: $before"

say "Installing $FILE ($FORMAT)"
case "$FORMAT" in
  deb) apt-get install -y -qq "$WORK/$FILE" >/dev/null ;;
  rpm)
    case "$family" in
      dnf) dnf install -y -q "$WORK/$FILE" ;;
      zypper) zypper --non-interactive --quiet install --allow-unsigned-rpm "$WORK/$FILE" ;;
      *) fail "an RPM package on $family" ;;
    esac ;;
  pacman) pacman -U --noconfirm "$WORK/$FILE" ;;
  archive) mkdir -p "$WORK/unpacked" && tar -xzf "$WORK/$FILE" -C "$WORK/unpacked" ;;
  *) fail "unknown format $FORMAT" ;;
esac

if [ "$FORMAT" = archive ]; then
  program="$WORK/unpacked/bin/$BINARY"
  [ -x "$program" ] || fail "the archive has no bin/$BINARY"
  [ -f "$WORK/unpacked/Licenses/THIRD-PARTY-NOTICES" ] || fail "the archive has no Licenses/THIRD-PARTY-NOTICES"
  [ "$KIND" = toolbox ] || [ -d "$WORK/unpacked/Resources/plugins" ] || fail "the archive has no bundled plug-ins"
  say "Unpacked: $(find "$WORK/unpacked" -type f | wc -l) files"
else
  program="/usr/bin/$PACKAGE"
  [ -x "/opt/$PACKAGE/bin/$BINARY" ] || fail "no /opt/$PACKAGE/bin/$BINARY"
  [ "$(readlink "/usr/bin/$PACKAGE")" = "/opt/$PACKAGE/bin/$BINARY" ] || fail "/usr/bin/$PACKAGE is not the link"
  for file in "/usr/share/applications/$PACKAGE.desktop" "/usr/share/icons/hicolor/256x256/apps/$PACKAGE.png" \
      "/usr/share/doc/$PACKAGE/copyright" "/opt/$PACKAGE/Licenses/THIRD-PARTY-NOTICES"; do
    [ -f "$file" ] || fail "no $file"
  done
  grep -q "^Exec=/opt/$PACKAGE/bin/$BINARY %F$" "/usr/share/applications/$PACKAGE.desktop" || fail "the desktop entry"
  case "$FORMAT" in
    deb) dpkg --verify "$PACKAGE" || fail "dpkg --verify"; dpkg-query -W "$PACKAGE" ;;
    rpm)
      rpm -q "$PACKAGE" | grep -q "^$PACKAGE-$VERSION-1.x86_64$" || fail "rpm -q: $(rpm -q "$PACKAGE")"
      verify="$(rpm -V "$PACKAGE" || true)"
      [ -z "$verify" ] || fail "rpm -V: $verify"
      rpm -qi "$PACKAGE"; rpm -q --requires "$PACKAGE" ;;
    pacman)
      pacman -Q "$PACKAGE" | grep -q "^$PACKAGE $VERSION-1$" || fail "pacman -Q: $(pacman -Q "$PACKAGE")"
      pacman -Qkk "$PACKAGE" || fail "pacman -Qkk"
      pacman -Qi "$PACKAGE" ;;
  esac
  say "Installed: $(find "/opt/$PACKAGE" -type f | wc -l) files in /opt/$PACKAGE"
fi

ZEN_DATA_DIR="$(mktemp -d)"
HOME="$(mktemp -d)"
export ZEN_DATA_DIR HOME ZEN_PLUGINS_CATALOG=none ZEN_RELEASES=none
if [ "$KIND" = ide ]; then
  answer="$("$program" --version)"
  say "$program --version: $answer"
  case "$answer" in *"$VERSION"*) ;; *) fail "--version does not say $VERSION" ;; esac
fi

rm -f "$SHOT"
draw() {
  ZEN_UI_SCREENSHOT="$SHOT" ZEN_UI_SCREENSHOT_DELAY=8 timeout 180 "$@" "$program" >/tmp/program.log 2>&1
}
if command -v Xvfb >/dev/null 2>&1; then
  say "Drawing the window under Xvfb"
  Xvfb :99 -screen 0 1600x1000x24 -nolisten tcp >/tmp/xvfb.log 2>&1 &
  xvfb=$!
  sleep 3
  DISPLAY=:99 draw || { cat /tmp/program.log; kill "$xvfb" 2>/dev/null || true; fail "the program did not draw its window"; }
  kill "$xvfb" 2>/dev/null || true
else
  say "Drawing the window on Xwayland under a headless weston"
  XDG_RUNTIME_DIR="$(mktemp -d)"
  export XDG_RUNTIME_DIR
  mkdir -p -m 1777 /tmp/.X11-unix
  weston --backend=headless --renderer=pixman --width=1600 --height=1000 --socket=zen-check --xwayland \
    --idle-time=0 >/tmp/weston.log 2>&1 &
  weston=$!
  for _ in 1 2 3 4 5 6 7 8 9 10; do [ -S /tmp/.X11-unix/X0 ] && break; sleep 1; done
  [ -S /tmp/.X11-unix/X0 ] || { cat /tmp/weston.log; fail "weston did not offer Xwayland"; }
  DISPLAY=:0 draw || { cat /tmp/program.log /tmp/weston.log; kill "$weston" 2>/dev/null || true; fail "the program did not draw its window"; }
  kill "$weston" 2>/dev/null || true
fi
[ "$(head -c 8 "$SHOT" | od -An -tx1 | tr -d ' \n')" = 89504e470d0a1a0a ] || fail "no PNG written"
[ "$(wc -c <"$SHOT")" -gt 20000 ] || fail "the snapshot is too small to be a drawn window"
say "The window was drawn: $SHOT ($(wc -c <"$SHOT") bytes)"

say "Removing $PACKAGE"
case "$FORMAT" in
  deb) apt-get purge -y -qq "$PACKAGE" >/dev/null ;;
  rpm)
    case "$family" in
      dnf) dnf remove -y -q "$PACKAGE" ;;
      zypper) zypper --non-interactive --quiet remove "$PACKAGE" ;;
    esac ;;
  pacman) pacman -R --noconfirm "$PACKAGE" ;;
  archive) rm -rf "$WORK/unpacked" ;;
esac
after="$(leftovers)"
[ -z "$after" ] || fail "left after the removal: $after"
[ ! -e "/usr/bin/$PACKAGE" ] && [ ! -L "/usr/bin/$PACKAGE" ] || fail "/usr/bin/$PACKAGE is left"
[ -d "$ZEN_DATA_DIR" ] || fail "the user's data folder is gone"
say "Removed; nothing named $PACKAGE is left outside the user's folders"
