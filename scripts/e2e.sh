#!/usr/bin/env bash
# End-to-end test on a real system: install a package, export, remove it,
# check `diff` sees it missing, `import --yes` puts it back, and `diff` is
# clean again. Runs as root in CI containers (archlinux, ubuntu, debian,
# fedora) or as a normal user on macOS.
#
#   scripts/e2e.sh <arch|ubuntu|debian|fedora|macos>
#
# LAZYPKG=path/to/lazypkg overrides the binary (default: lazypkg on PATH).
# E2E_OUT=dir copies the exported snapshot there (the cross-distro test uses it).
# This installs and removes packages: only run it in a throwaway container or
# CI runner, never on your own machine.
set -euo pipefail

distro=${1:?usage: e2e.sh <arch|ubuntu|debian|fedora|macos>}
lazypkg=${LAZYPKG:-lazypkg}
work=${TMPDIR:-/tmp}/lazypkg-e2e
mkdir -p "$work"
snapshot=$work/snapshot.toml
pkg=tree

step() { printf '\n==> %s\n' "$*"; }
fail() { printf '\nFAIL: %s\n' "$*" >&2; exit 1; }

case $distro in
  arch)
    manager=pacman
    install() { pacman -S --noconfirm --needed "$@"; }
    remove() { pacman -Rns --noconfirm "$@"; }
    pacman -Sy --noconfirm --needed archlinux-keyring >/dev/null
    ;;
  ubuntu|debian)
    manager=apt
    export DEBIAN_FRONTEND=noninteractive
    install() { apt-get install -y -qq "$@" >/dev/null; }
    remove() { apt-get remove -y -qq "$@" >/dev/null; }
    apt-get update -qq
    ;;
  fedora)
    manager=dnf
    install() { dnf install -y -q "$@"; }
    remove() { dnf remove -y -q "$@"; }
    ;;
  macos)
    manager=brew
    export HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_INSTALL_CLEANUP=1
    install() { brew install --quiet "$@"; }
    remove() { brew uninstall --quiet "$@"; }
    ;;
  *) fail "unknown distro '$distro'" ;;
esac

step "lazypkg version"
"$lazypkg" --version

step "install $pkg with $manager"
install "$pkg"
# On Arch, also install fd: the cross-distro job checks it becomes fd-find.
if [ "$distro" = arch ]; then install fd; fi

step "list shows $pkg"
"$lazypkg" list --manager "$manager" | grep -E "^$manager: $pkg(@|$)" \
  || fail "$pkg not listed by 'lazypkg list --manager $manager'"

step "export"
"$lazypkg" export -o "$snapshot"
grep -q "\"$pkg\"" "$snapshot" || fail "$pkg missing from the exported snapshot"
if [ -n "${E2E_OUT:-}" ]; then cp "$snapshot" "$E2E_OUT/$distro.toml"; fi

step "remove $pkg"
remove "$pkg"

step "diff reports $pkg as missing"
diff_out=$("$lazypkg" diff "$snapshot" 2>&1) || true
printf '%s\n' "$diff_out"
printf '%s\n' "$diff_out" | grep -qx "  - $pkg" || fail "diff did not report $pkg as missing"

step "import --yes reinstalls it"
"$lazypkg" import "$snapshot" --yes

step "diff is clean again"
diff_out=$("$lazypkg" diff "$snapshot" 2>&1) || true
printf '%s\n' "$diff_out"
printf '%s\n' "$diff_out" | grep -q "This machine matches the snapshot" \
  || fail "diff not clean after import"

# A language manager too, where one is cheap to set up.
if [ "$distro" = ubuntu ]; then
  step "pipx round trip"
  install pipx
  pipx install pycowsay >/dev/null
  "$lazypkg" list --manager pipx | grep -q "^pipx: pycowsay" || fail "pipx package not listed"
  "$lazypkg" export -o "$work/pipx.toml" >/dev/null
  pipx uninstall pycowsay >/dev/null
  "$lazypkg" import "$work/pipx.toml" --yes
  pipx list --short | grep -q "^pycowsay " || fail "import did not reinstall the pipx package"
fi

if [ "$distro" = fedora ]; then
  step "flatpak lists without errors"
  install flatpak
  "$lazypkg" list --manager flatpak >/dev/null
fi

if [ "$distro" = macos ]; then
  step "brew-cask lists without errors"
  "$lazypkg" list --manager brew-cask >/dev/null
fi

step "doctor"
doctor_out=$("$lazypkg" doctor 2>&1) || true
printf '%s\n' "$doctor_out"
if printf '%s\n' "$doctor_out" | grep -q '^✗'; then fail "doctor reported a problem"; fi

printf '\nPASS: %s\n' "$distro"
