# Changelog

All notable changes to lazypkg are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added
- **`lazypkg doctor`** finds problems and says how to fix each one: install folders missing from `PATH`, no `sudo`/`doas`/`pkexec`, AUR packages without paru or yay, pip blocked by PEP 668 (only when you use pip), managers that fail to list, an unreadable snapshot or bad `[map]` entries, and tools installed by more than one manager. It exits with 2 when something needs attention.
- **New package managers:** `uv` (Python tools from `uv tool install`), `flatpak` apps (Linux) and `brew-cask` (macOS apps).
- TOML managers can set `platforms = ["linux"]` / `["macos"]` to only appear where they work.
- **Move between distros:** when a snapshot's system package manager (pacman, apt, dnf, brew) isn't on this machine, `import` and `diff` translate package names to the one that is (`fd` ↔ `fd-find`). Packages with no known equivalent are listed as skipped, never guessed. Add your own translations in a `[map]` section; `export` keeps it.
- `lazypkg diff [file]` compares this machine with a snapshot: `-` lines are in the snapshot but missing here, `+` lines are only on this machine. Managers that can't be compared are reported as skipped (exit code 2), never as "everything missing".

### Fixed
- **Homebrew:** formulae from third-party taps (`user/tap/name`) are no longer seen as missing on every `import` and `diff`.
- **cargo:** crates installed from git are now reinstalled from the same repository and branch, tag or rev, instead of a crate with the same name from crates.io. Their source is saved in a `[packages.cargo.sources]` table. Local path installs and other registries are listed as skipped instead of being installed from the wrong place.
- `diff` and `import` no longer call a package missing when it's installed as a dependency. pacman, apt, dnf, brew and the AUR now check every installed package, not just the ones you installed explicitly. TOML managers can do the same with an optional `[present]` section.
- **macOS:** cheatsheets now use tldr's macOS pages (`osx`) instead of the Linux ones, and tealdeer's macOS cache (`~/Library/Caches`) is checked before downloading.
- **macOS:** lazypkg no longer opens an "install developer tools" dialog on Macs without the Xcode Command Line Tools, where `/usr/bin/pip3` is only a stub.

## [0.3.0] - 2026-11-29

### Added
- Press `/` in the managers panel to search every package manager at once; each result shows which manager installed it.
- Mouse support: click a panel or item to select it, and scroll to move through lists.
- **AUR support:** explicitly installed AUR packages (`pacman -Qem`) are listed, exported and reinstalled with paru or yay.
- A demo GIF at the top of the README.

### Fixed
- A stray `\n` in the contributing guide's list of built-in managers.

## [0.2.0] - 2026-11-26

### Added
- **pacman, apt, Homebrew and gem support.** lazypkg now covers ten package managers.
- **Package managers defined in TOML.** Add or override a manager with a short file in `~/.config/lazypkg/managers/`, no Rust or rebuild needed. Invalid files produce a warning that names the file and the problem.
- `lazypkg import --dry-run` shows what would be installed; `--yes` skips the confirmation for setup scripts.
- `lazypkg list --manager <name>`; an unknown name is an error.
- Exit codes: 0 ok, 1 error, 2 partial failure.
- Loading spinners, empty-state messages and a status line that stays visible for 4 seconds.

### Changed
- Uninstall always asks first and shows the exact command, including whether it needs root.
- Commands that need `sudo`/`doas`/`pkexec` pause the TUI so the password prompt works, then bring you back.
- Export writes atomically, keeps the previous file as `snapshot.toml.bak`, and uses sorted keys for clean git diffs.
- Import installs system managers first, compares Python names case-insensitively (PEP 503), and explains every skipped package.
- `pip install`/`uninstall` failures caused by PEP 668 suggest pipx or uv.
- TLS via rustls instead of OpenSSL; tokio removed. Smaller binary, no system TLS library needed.

### Fixed
- **Security:** package names from a snapshot that start with `-` (e.g. `--index-url=https://…`), or contain spaces or control characters, are rejected before anything runs.
- npm uninstall no longer silently retries with `pkexec`.
- Import no longer reinstalls everything when a manager fails to list its packages.
- Export no longer drops managers that failed to list, or overwrites an unreadable snapshot.
- `dnf install` during import now asks for root instead of always failing.
- Pressing `e` no longer freezes the TUI; export runs in the background.
- Uninstall output no longer draws over the TUI.
- While a confirmation or help popup is open, other keys no longer act on the list behind it.
- The tools list no longer gets stuck on "Loading…" when switching managers quickly.
- The `--help` cheatsheet fallback only runs binaries found on `PATH`, with a 2-second timeout.
- Cheatsheets for scoped npm packages (`@scope/pkg`).

## [0.1.0] - 2026-03-23

First release: a TUI listing cargo, dnf, pip, pipx, npm and pnpm packages, with tldr cheatsheets, uninstall, and snapshot export/import.

[Unreleased]: https://github.com/itxmjr/LazyPkg/compare/v0.3.0...HEAD
[0.3.0]: https://github.com/itxmjr/LazyPkg/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/itxmjr/LazyPkg/compare/5560ab1...v0.2.0
[0.1.0]: https://crates.io/crates/lazypkg/0.1.0
