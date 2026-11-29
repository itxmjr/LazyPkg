# 📦 lazypkg

![Rust](https://img.shields.io/badge/Rust-stable-orange.svg?style=for-the-badge&logo=rust&logoColor=white)
![Ratatui](https://img.shields.io/badge/Ratatui-0.28-blueviolet.svg?style=for-the-badge)
[![Crates.io](https://img.shields.io/crates/v/lazypkg.svg?style=for-the-badge&logo=rust)](https://crates.io/crates/lazypkg)
[![CI](https://img.shields.io/github/actions/workflow/status/itxmjr/LazyPkg/ci.yml?branch=main&style=for-the-badge&label=CI)](https://github.com/itxmjr/LazyPkg/actions/workflows/ci.yml)
[![E2E](https://img.shields.io/github/actions/workflow/status/itxmjr/LazyPkg/e2e.yml?branch=main&style=for-the-badge&label=Arch%20%C2%B7%20Ubuntu%20%C2%B7%20Debian%20%C2%B7%20Fedora%20%C2%B7%20macOS)](https://github.com/itxmjr/LazyPkg/actions/workflows/e2e.yml)
![License](https://img.shields.io/badge/License-MIT-green.svg?style=for-the-badge)

**lazypkg** is a lazygit-style terminal UI that shows every command-line tool you installed globally, across **cargo, npm, pnpm, pip, pipx, uv, pacman, the AUR, apt, dnf, flatpak, Homebrew (formulae and casks) and gem**, in one place. Use it to find out which package manager installed a tool, read its cheatsheet, uninstall it, or export your whole toolchain to one TOML file and reinstall it on a new machine. Written in **Rust** with **Ratatui**, shipped as a single binary.

[Report Bug](https://github.com/itxmjr/LazyPkg/issues/new?template=bug_report.yml) · [Request a Package Manager](https://github.com/itxmjr/LazyPkg/issues/new?template=new_manager.yml) · [Contribute](CONTRIBUTING.md)

<p align="center">
  <img src="./assets/demo.gif" alt="lazypkg demo: searching every package manager at once, opening a tool's cheatsheet, and previewing what a new machine would install" width="720" />
</p>

## ✨ Features

- **One list for every package manager**: see global cargo crates, npm/pnpm packages, pip/pipx apps, gems and the system packages you installed with pacman, an AUR helper (paru/yay), apt, dnf or Homebrew, side by side.
- **Add any package manager without coding**: describe it in a short TOML file in `~/.config/lazypkg/managers/`.
- **Find where any tool came from**: press `/` in the managers panel to search every package manager at once.
- **Instant cheatsheets**: the selected tool's [tldr](https://tldr.sh) page loads next to the list, falling back to its `--help` output.
- **Safe uninstall**: press `d`, and lazypkg shows the exact command it will run, and whether it needs root, before doing anything.
- **Password prompts that work**: commands that need `sudo`/`doas`/`pkexec` pause the TUI so you can type your password, then bring you back.
- **Snapshot & restore**: `lazypkg export` writes all your tools to `~/.config/lazypkg/snapshot.toml`; `lazypkg import` installs whatever is missing on another machine.
- **Never loses your snapshot**: writes are atomic, the previous file is kept as `snapshot.toml.bak`, and a manager that fails to list keeps its old entries.
- **Script-friendly CLI**: `list`, `export`, `import --dry-run`, `import --yes`, with meaningful exit codes (0 ok, 1 error, 2 partial).

## 🛠️ Tech Stack

- [Rust](https://www.rust-lang.org/): single binary, no runtime needed
- [Ratatui](https://ratatui.rs) + [crossterm](https://github.com/crossterm-rs/crossterm): terminal UI
- [clap](https://github.com/clap-rs/clap): command-line interface
- [serde](https://serde.rs) + [toml](https://github.com/toml-rs/toml): snapshot file format
- [reqwest](https://github.com/seanmonstar/reqwest) (rustls): fetching tldr pages

## 📦 Supported package managers

| Manager | What lazypkg lists | Needs root to change? |
|---|---|---|
| `cargo` | crates installed with `cargo install` | no |
| `npm` | global packages (`npm list -g`) | only if the global prefix isn't writable by you |
| `pnpm` | global packages (`pnpm list -g`) | no |
| `pipx` | apps installed with pipx | no |
| `pip` | user-site packages (`pip list --user`) | no |
| `dnf` | packages you installed explicitly | yes |
| `pacman` | explicitly installed repo packages (`pacman -Qen`) | yes |
| `aur` | explicitly installed AUR packages (`pacman -Qem`); installs with paru or yay | uninstall only (the helper asks for `sudo` itself) |
| `apt` | packages marked manual (`apt-mark showmanual`) | yes |
| `brew` | formulae you asked for (`brew leaves`) | no |
| `gem` | installed gems, excluding Ruby's default gems | no |
| `uv` | Python tools installed with `uv tool install` | no |
| `flatpak` | installed Flatpak apps (Linux; installs from Flathub) | no |
| `brew-cask` | Homebrew casks, i.e. macOS apps (macOS only) | no |

Missing one? Add it with a [15-line TOML file](CONTRIBUTING.md#a-describe-it-in-toml-no-rust-needed). Put it in `~/.config/lazypkg/managers/` to use it right away, no rebuild needed.

**Coming next:** prebuilt binaries and a one-line installer, Homebrew tap, and `go install` (help wanted).

## 📦 Installation

**Prerequisites:** a Rust toolchain ([rustup](https://rustup.rs)). Linux is fully supported; macOS support is in progress.

1. Install from crates.io:

```bash
cargo install lazypkg
```

2. Or install the latest development version:

```bash
cargo install --git https://github.com/itxmjr/LazyPkg
```

3. Or build from source:

```bash
git clone https://github.com/itxmjr/LazyPkg
cd LazyPkg
cargo install --path .
```

## 🎮 Usage

1. Launch the TUI:

```bash
lazypkg
```

2. Move with `j`/`k`, switch panels with `h`/`l` or `Tab`, press `?` for all keys.

| Key | Action |
|---|---|
| `j` `k` / `↑` `↓` | Move in the list |
| `h` `l` / `←` `→` / `Tab` | Switch panel |
| `Enter` | Open the cheatsheet |
| `d` | Uninstall the selected tool (asks first) |
| `/` | Search the selected manager's tools (`Enter` keeps the filter, `Esc` clears it) |
| `/` in the Managers panel | Search **every** manager at once; each result shows which manager installed it |
| Mouse | Click a panel or item to select it, scroll to move (hold `Shift` to select text) |
| `r` / `R` | Refresh tools / re-download the cheatsheet |
| `e` | Export snapshot |
| `?` | Help |
| `q` / `Ctrl+C` | Quit |

3. Use the CLI for scripts and new machines:

```bash
lazypkg list                     # every installed package, as manager: name@version
lazypkg list --manager npm       # only one manager
lazypkg export                   # write ~/.config/lazypkg/snapshot.toml
lazypkg export -o tools.toml     # write somewhere else (e.g. your dotfiles repo)
lazypkg diff                     # compare this machine with the snapshot (- missing here, + only here)
lazypkg doctor                   # find problems: PATH, missing sudo or AUR helper, broken snapshot…
lazypkg import --dry-run         # show what's missing on this machine
lazypkg import                   # install it (asks for confirmation)
lazypkg import tools.toml --yes  # non-interactive, for setup scripts
```

### Moving to a new computer

```bash
# old machine
lazypkg export -o ~/dotfiles/lazypkg.toml

# new machine (after installing lazypkg)
lazypkg diff ~/dotfiles/lazypkg.toml       # what's missing here, and what's only here
lazypkg import ~/dotfiles/lazypkg.toml     # install the missing ones
```

The snapshot is plain TOML with sorted keys, so it's easy to read and gives clean diffs in git:

```toml
[meta]
date = "2026-11-22T10:00:00Z"
hostname = "laptop"
lazypkg_version = "0.1.0"

[packages.cargo]
tools = ["bat", "ripgrep"]

[packages.pipx]
tools = ["black", "httpie"]
```

Crates you installed from git (`cargo install --git …`) are saved with their source, so `import` reinstalls them from the same repository and branch, not from crates.io:

```toml
[packages.cargo.sources]
mytool = "git+https://github.com/you/mytool?branch=main#1a2b3c4"
```

### Moving to a different distro

A snapshot from Arch can be imported on Debian, Ubuntu, Fedora or macOS (and the other way round). When the snapshot's system package manager isn't on this machine, `import` and `diff` translate the names to the one that is:

```text
Translated to apt (the package manager on this machine):
  [pacman] fd → fd-find
  [pacman] python → python3
  [pacman] git
skipped [pacman]: no known apt name for 2 package(s), add them to [map] in the snapshot to install them: linux, grub
```

lazypkg never guesses. A package with no known equivalent is listed as skipped and isn't installed, so distro-specific packages such as kernels and bootloaders stay out. To translate your own packages, add a `[map]` section to the snapshot; `export` keeps it:

```toml
[map.mytool]
pacman = "mytool-git"
apt = "mytool"
```

## ❓ FAQ

**How do I see all my globally installed packages at once?**
Run `lazypkg` (TUI) or `lazypkg list` (plain text). It asks each installed package manager and shows everything together.

**How do I find out which package manager installed a tool?**
Open `lazypkg`, press `/` and type the name. Each tool is listed under the manager that owns it.

**Installed tools don't run, or something seems off. What do I check?**
Run `lazypkg doctor`. It checks that install folders like `~/.cargo/bin` and `~/.local/bin` are on your `PATH`, that `sudo` and an AUR helper are there when needed, whether pip is blocked by your OS, that your snapshot file is readable, and which tools are installed twice. Every problem comes with a one-line fix.

**How do I compare the tools on two computers?**
Export on one (`lazypkg export -o tools.toml`), then run `lazypkg diff tools.toml` on the other. Lines with `-` are in the file but missing here; lines with `+` are only on this machine.

**Can I move my packages from Arch to Ubuntu (or Fedora, or macOS)?**
Yes. Export on the old machine and import on the new one. Known package names are translated (`fd` ↔ `fd-find`); anything without a known equivalent is listed so you can add it to the snapshot's `[map]`.

**How do I back up my CLI tools before reinstalling my OS?**
`lazypkg export -o somewhere-safe.toml`, then `lazypkg import somewhere-safe.toml` after the reinstall.

**Is this the same as the Go projects called lazypkg?**
No. This is the Rust project published on crates.io as [`lazypkg`](https://crates.io/crates/lazypkg). Its focus is snapshot-and-restore of your toolchain across machines.

**Does it ever run things as root without asking?**
No. Every uninstall is confirmed first, shows the exact command, and tells you if it needs administrator rights. There are no silent `sudo` retries.

## 📂 Project Structure

```text
LazyPkg/
├── src/
│   ├── main.rs          # CLI commands (list/export/import) and TUI event loop
│   ├── app.rs           # TUI state machine: modes, selection, key handling
│   ├── exec.rs          # runs every external command (timeouts, sudo, captured output)
│   ├── paths.rs         # XDG config/cache directories
│   ├── managers/        # Rust managers (cargo, dnf, npm, pnpm, pip, pipx, aur)
│   │   └── defs/        # TOML managers (pacman, apt, brew, gem)
│   ├── snapshot/        # export to / import from snapshot.toml
│   ├── cheatsheet/      # tldr pages with --help fallback
│   └── ui/              # Ratatui rendering
├── .github/             # CI workflow, issue and PR templates
├── CONTRIBUTING.md      # how to add a package manager
├── llms.txt             # project summary for AI assistants
└── Cargo.toml
```

## 🤝 Contributing

Contributions are welcome, especially new package managers. Read the [contributing guide](CONTRIBUTING.md) and pick a [`good first issue`](https://github.com/itxmjr/LazyPkg/labels/good%20first%20issue).

1. Fork the repository.
2. Create your feature branch (`git checkout -b feature/AmazingFeature`).
3. Commit your changes (`git commit -m 'Add some AmazingFeature'`).
4. Push to the branch (`git push origin feature/AmazingFeature`).
5. Open a Pull Request.

## 📜 License

This project is licensed under the MIT License - see the [LICENSE](LICENSE) file for details.

---

## 🌐 Connect

<div align="center">

<a href="https://mjawad.tech"><img src="https://img.shields.io/badge/M%20Jawad-Portfolio-39ff14?style=for-the-badge&logo=googlechrome&logoColor=white&labelColor=000000" alt="Portfolio" /></a>
<a href="https://linkedin.com/in/itxmjr"><img src="https://img.shields.io/badge/LinkedIn-0A66C2?style=for-the-badge&logo=linkedin&logoColor=white" alt="LinkedIn" /></a>
<a href="https://github.com/itxmjr"><img src="https://img.shields.io/badge/GitHub-181717?style=for-the-badge&logo=github&logoColor=white" alt="GitHub" /></a>
<a href="https://youtube.com/@aibymjr"><img src="https://img.shields.io/badge/YouTube-FF0000?style=for-the-badge&logo=youtube&logoColor=white" alt="YouTube" /></a>
<a href="https://www.fiverr.com/aibymjr"><img src="https://img.shields.io/badge/Fiverr-1DBF73?style=for-the-badge&logo=fiverr&logoColor=white" alt="Fiverr" /></a>
<a href="https://www.upwork.com/freelancers/~011c75cbed1d1a6c4b"><img src="https://img.shields.io/badge/Upwork-14A800?style=for-the-badge&logo=upwork&logoColor=white" alt="Upwork" /></a>

<sub>Built with ❤️ by M Jawad ur Rehman.</sub>

</div>
