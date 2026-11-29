//! `lazypkg doctor`: find problems that would stop lazypkg (or the tools it
//! installs) from working on this machine, each with a one-line fix.
//!
//! Every check is a small pure function over facts gathered in `run`, so the
//! logic is tested without real package managers.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::exec::{self, Cmd};
use crate::managers::{all_managers, validate_package_name};
use crate::snapshot::export::{list_all_managers, Listing};
use crate::snapshot::translate::SYSTEM_MANAGERS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Check {
    pub level: Level,
    pub title: String,
    /// What to do about it (empty for passing checks).
    pub fix: String,
}

impl Check {
    fn ok(title: impl Into<String>) -> Self {
        Check {
            level: Level::Ok,
            title: title.into(),
            fix: String::new(),
        }
    }

    fn warn(title: impl Into<String>, fix: impl Into<String>) -> Self {
        Check {
            level: Level::Warn,
            title: title.into(),
            fix: fix.into(),
        }
    }

    fn fail(title: impl Into<String>, fix: impl Into<String>) -> Self {
        Check {
            level: Level::Fail,
            title: title.into(),
            fix: fix.into(),
        }
    }
}

/// Run every check against this machine.
pub fn run() -> Vec<Check> {
    let managers = all_managers();
    let available: Vec<&str> = managers
        .iter()
        .filter(|m| m.is_available())
        .map(|m| m.name())
        .collect();
    let listings = list_all_managers();

    let mut checks = vec![check_managers(&available), check_listings(&listings)];

    let home = std::env::var_os("HOME").map(PathBuf::from);
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    let bin_dirs = install_bin_dirs(&available, home.as_deref());
    let existing: Vec<(String, PathBuf)> =
        bin_dirs.into_iter().filter(|(_, d)| d.is_dir()).collect();
    checks.extend(check_path(&path_var, &existing));

    if available.contains(&"pip") && pip_in_use(&listings) {
        checks.extend(check_pip(pip_externally_managed()));
    }
    if exec::which("pacman").is_some() {
        let foreign = exec::run_captured(
            &Cmd::new("pacman", &["-Qqem"]),
            Some(Duration::from_secs(30)),
        )
        .map(|out| out.stdout.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0);
        let helper = ["paru", "yay"]
            .into_iter()
            .find(|h| exec::which(h).is_some());
        checks.extend(check_aur(foreign, helper));
    }

    let needs_root: Vec<&str> = managers
        .iter()
        .filter(|m| m.is_available() && m.install_cmd("x").will_elevate())
        .map(|m| m.name())
        .collect();
    checks.extend(check_elevation(&needs_root, exec::elevation_tool()));

    checks.push(check_snapshot());
    checks.extend(check_duplicates(&listings));
    checks
}

fn check_managers(available: &[&str]) -> Check {
    if available.is_empty() {
        Check::fail(
            "No supported package managers found on PATH",
            "Install one (cargo, npm, pipx, …) or add a TOML definition in ~/.config/lazypkg/managers/",
        )
    } else {
        Check::ok(format!("Package managers: {}", available.join(", ")))
    }
}

fn check_listings(listings: &[(String, Listing)]) -> Check {
    let failed: Vec<String> = listings
        .iter()
        .filter_map(|(name, l)| match l {
            Listing::Failed(err) => Some(format!("{} ({})", name, first_line(err))),
            _ => None,
        })
        .collect();
    if failed.is_empty() {
        Check::ok("Every package manager lists its packages")
    } else {
        Check::warn(
            format!("Could not list packages: {}", failed.join("; ")),
            "Run that manager's list command yourself to see the full error; export keeps its previous entries meanwhile",
        )
    }
}

/// Folders where managers put the programs they install, by manager.
fn install_bin_dirs(available: &[&str], home: Option<&Path>) -> Vec<(String, PathBuf)> {
    let mut dirs = Vec::new();
    let env_dir = |var: &str| {
        std::env::var_os(var)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if available.contains(&"cargo") {
        let cargo_home = env_dir("CARGO_HOME").or_else(|| home.map(|h| h.join(".cargo")));
        dirs.extend(cargo_home.map(|d| ("cargo".to_string(), d.join("bin"))));
    }
    for (manager, var) in [("pipx", "PIPX_BIN_DIR"), ("uv", "UV_TOOL_BIN_DIR")] {
        if available.contains(&manager) {
            let dir = env_dir(var).or_else(|| home.map(|h| h.join(".local").join("bin")));
            dirs.extend(dir.map(|d| (manager.to_string(), d)));
        }
    }
    if available.contains(&"npm") {
        if let Ok(out) = exec::run_captured(
            &Cmd::new("npm", &["prefix", "-g"]),
            Some(Duration::from_secs(15)),
        ) {
            let prefix = PathBuf::from(out.stdout.trim());
            if out.status.success() && prefix.is_absolute() {
                dirs.push(("npm".to_string(), prefix.join("bin")));
            }
        }
    }
    dirs
}

/// Warn about install folders that aren't on PATH: tools there won't run.
fn check_path(path_var: &OsStr, dirs: &[(String, PathBuf)]) -> Vec<Check> {
    let on_path: Vec<PathBuf> = std::env::split_paths(path_var).collect();
    let mut seen = Vec::new();
    let mut checks = Vec::new();
    for (manager, dir) in dirs {
        if seen.contains(dir) {
            continue;
        }
        seen.push(dir.clone());
        if !on_path.iter().any(|p| p == dir) {
            checks.push(Check::warn(
                format!(
                    "{} is not on your PATH, so tools installed with {} won't run",
                    dir.display(),
                    manager
                ),
                format!(
                    "Add it to PATH in your shell config, e.g. export PATH=\"{}:$PATH\"",
                    dir.display()
                ),
            ));
        }
    }
    if checks.is_empty() && !dirs.is_empty() {
        checks.push(Check::ok("Install folders are on PATH"));
    }
    checks
}

/// Whether pip packages matter here: some are installed, or the snapshot has
/// some to reinstall. Most distros block pip (PEP 668); that's only worth a
/// warning for people who actually use it.
fn pip_in_use(listings: &[(String, Listing)]) -> bool {
    let installed = listings
        .iter()
        .any(|(name, l)| name == "pip" && matches!(l, Listing::Listed(tools) if !tools.is_empty()));
    let in_snapshot = crate::snapshot::export::default_snapshot_path()
        .ok()
        .and_then(|p| crate::snapshot::import::read_snapshot(&p).ok())
        .is_some_and(|snap| {
            snap.packages
                .get("pip")
                .is_some_and(|m| !m.tools.is_empty())
        });
    installed || in_snapshot
}

/// Whether the system Python refuses `pip install` (PEP 668).
fn pip_externally_managed() -> bool {
    let Ok(out) = exec::run_captured(
        &Cmd::new(
            "python3",
            &[
                "-c",
                "import sysconfig; print(sysconfig.get_path('stdlib'))",
            ],
        ),
        Some(Duration::from_secs(10)),
    ) else {
        return false;
    };
    let stdlib = PathBuf::from(out.stdout.trim());
    out.status.success() && stdlib.join("EXTERNALLY-MANAGED").exists()
}

fn check_pip(externally_managed: bool) -> Option<Check> {
    externally_managed.then(|| {
        Check::warn(
            "pip can't install packages here: this Python is managed by your OS (PEP 668)",
            "Install command-line tools with pipx or uv instead; `import` will fail for pip packages",
        )
    })
}

fn check_aur(foreign_packages: usize, helper: Option<&str>) -> Option<Check> {
    if foreign_packages == 0 {
        return None;
    }
    Some(match helper {
        Some(h) => Check::ok(format!(
            "{} AUR packages, AUR helper: {}",
            foreign_packages, h
        )),
        None => Check::warn(
            format!(
                "{} AUR packages are installed but no AUR helper was found",
                foreign_packages
            ),
            "Install paru or yay so lazypkg can list and reinstall them",
        ),
    })
}

fn check_elevation(needs_root: &[&str], tool: Option<&str>) -> Option<Check> {
    if needs_root.is_empty() {
        return None;
    }
    Some(match tool {
        Some(t) => Check::ok(format!("Administrator commands will use {}", t)),
        None => Check::fail(
            format!(
                "{} need administrator rights, but sudo, doas and pkexec are all missing",
                needs_root.join(", ")
            ),
            "Install sudo (or doas), or run lazypkg as root",
        ),
    })
}

fn check_snapshot() -> Check {
    let path = match crate::snapshot::export::default_snapshot_path() {
        Ok(p) => p,
        Err(e) => return Check::fail("Can't find the config folder", format!("{:#}", e)),
    };
    if !path.exists() {
        return Check::ok(format!(
            "No snapshot yet ({}); run `lazypkg export` to create one",
            path.display()
        ));
    }
    match crate::snapshot::import::read_snapshot(&path) {
        Ok(snap) => match check_map(&snap.map) {
            Some(problem) => problem,
            None => {
                let total: usize = snap.packages.values().map(|m| m.tools.len()).sum();
                Check::ok(format!("Snapshot {} ({} packages)", path.display(), total))
            }
        },
        Err(e) => Check::fail(
            format!("Snapshot {} can't be read", path.display()),
            format!("Fix the TOML or move the file away: {:#}", e),
        ),
    }
}

/// Problems in a snapshot's hand-written `[map]` section.
fn check_map(map: &BTreeMap<String, crate::snapshot::translate::Entry>) -> Option<Check> {
    let mut problems = Vec::new();
    for (label, entry) in map {
        for (manager, name) in entry {
            if !SYSTEM_MANAGERS.contains(&manager.as_str()) {
                problems.push(format!(
                    "[map.{}] {}: only {} are translated",
                    label,
                    manager,
                    SYSTEM_MANAGERS.join(", ")
                ));
            } else if let Err(reason) = validate_package_name(name) {
                problems.push(format!(
                    "[map.{}] {} = '{}': {}",
                    label, manager, name, reason
                ));
            }
        }
    }
    (!problems.is_empty()).then(|| {
        Check::warn(
            format!("Snapshot [map] has problems: {}", problems.join("; ")),
            "Fix those entries; they are ignored or refused on import",
        )
    })
}

/// Tools installed by more than one manager: which copy runs depends on PATH.
fn check_duplicates(listings: &[(String, Listing)]) -> Option<Check> {
    let mut by_name: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for (manager, listing) in listings {
        if let Listing::Listed(tools) = listing {
            for tool in tools {
                by_name
                    .entry(tool.to_lowercase())
                    .or_default()
                    .push(manager);
            }
        }
    }
    let dups: Vec<String> = by_name
        .into_iter()
        .filter(|(_, managers)| managers.len() > 1)
        .map(|(name, managers)| format!("{} ({})", name, managers.join(", ")))
        .collect();
    (!dups.is_empty()).then(|| {
        let shown: Vec<&str> = dups.iter().take(5).map(String::as_str).collect();
        let more = dups.len().saturating_sub(shown.len());
        let mut title = format!("Installed by more than one manager: {}", shown.join(", "));
        if more > 0 {
            title.push_str(&format!(" and {} more", more));
        }
        Check::warn(
            title,
            "Uninstall the copies you don't use; the one first on PATH is the one that runs",
        )
    })
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(manager: &str, tools: &[&str]) -> (String, Listing) {
        (
            manager.to_string(),
            Listing::Listed(tools.iter().map(|t| t.to_string()).collect()),
        )
    }

    #[test]
    fn no_managers_is_a_failure() {
        assert_eq!(check_managers(&[]).level, Level::Fail);
        assert_eq!(check_managers(&["cargo"]).level, Level::Ok);
    }

    #[test]
    fn failed_listings_are_named() {
        let check = check_listings(&[
            listed("cargo", &[]),
            ("npm".into(), Listing::Failed("boom\nmore".into())),
        ]);
        assert_eq!(check.level, Level::Warn);
        assert!(check.title.contains("npm (boom)"));
    }

    #[test]
    fn install_folder_missing_from_path_is_reported_once() {
        let path_var = std::env::join_paths(["/usr/bin", "/home/u/.cargo/bin"]).unwrap();
        let dirs = vec![
            ("cargo".to_string(), PathBuf::from("/home/u/.cargo/bin")),
            ("pipx".to_string(), PathBuf::from("/home/u/.local/bin")),
            ("uv".to_string(), PathBuf::from("/home/u/.local/bin")),
        ];
        let checks = check_path(&path_var, &dirs);
        assert_eq!(checks.len(), 1);
        assert!(checks[0]
            .title
            .starts_with("/home/u/.local/bin is not on your PATH"));
    }

    #[test]
    fn all_folders_on_path_is_ok() {
        let path_var = std::env::join_paths(["/home/u/.cargo/bin"]).unwrap();
        let dirs = vec![("cargo".to_string(), PathBuf::from("/home/u/.cargo/bin"))];
        assert_eq!(check_path(&path_var, &dirs)[0].level, Level::Ok);
    }

    #[test]
    fn aur_without_helper_warns() {
        assert_eq!(check_aur(0, None), None);
        assert_eq!(check_aur(3, Some("yay")).unwrap().level, Level::Ok);
        assert_eq!(check_aur(3, None).unwrap().level, Level::Warn);
    }

    #[test]
    fn root_needed_without_sudo_fails() {
        assert_eq!(check_elevation(&[], None), None);
        assert_eq!(
            check_elevation(&["pacman"], Some("sudo")).unwrap().level,
            Level::Ok
        );
        assert_eq!(
            check_elevation(&["pacman"], None).unwrap().level,
            Level::Fail
        );
    }

    #[test]
    fn pip_blocked_by_pep668_warns() {
        assert_eq!(check_pip(false), None);
        assert_eq!(check_pip(true).unwrap().level, Level::Warn);
    }

    #[test]
    fn bad_map_entries_are_reported() {
        let map: BTreeMap<String, crate::snapshot::translate::Entry> = toml::from_str(
            "[ok]\npacman = \"fd\"\napt = \"fd-find\"\n[bad]\ncargo = \"x\"\napt = \"--evil\"\n",
        )
        .unwrap();
        let check = check_map(&map).unwrap();
        assert!(check.title.contains("[map.bad] cargo"));
        assert!(check.title.contains("'--evil'"));
        assert!(!check.title.contains("[map.ok]"));
    }

    #[test]
    fn duplicates_across_managers_are_listed() {
        let check = check_duplicates(&[
            listed("cargo", &["ripgrep", "bat"]),
            listed("pacman", &["ripgrep", "git"]),
        ])
        .unwrap();
        assert_eq!(
            check.title,
            "Installed by more than one manager: ripgrep (cargo, pacman)"
        );
        assert_eq!(check_duplicates(&[listed("cargo", &["bat"])]), None);
    }
}
