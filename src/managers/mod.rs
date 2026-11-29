use anyhow::Result;
use std::sync::Arc;

use crate::exec::Cmd;

pub mod aur;
pub mod cargo;
pub mod declarative;
pub mod dnf;
pub mod npm;
pub mod pip;
pub mod pipx;
pub mod pnpm;
pub mod uv;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool {
    pub name: String,
    pub version: Option<String>,
    pub manager: String,
}

/// A package manager lazypkg can inspect and drive.
///
/// Managers never run install/uninstall themselves: they *describe* the command
/// (`install_cmd` / `uninstall_cmd`) and the caller decides how to run it
/// (captured in the background, or attached to the terminal when it needs root
/// or prints progress). This keeps elevation explicit and output off the TUI.
pub trait PackageManager: Send + Sync {
    fn name(&self) -> &str;
    fn icon(&self) -> &str;
    /// Cheap check (no process spawn) for whether this manager exists here.
    fn is_available(&self) -> bool;
    fn list_installed(&self) -> Result<Vec<Tool>>;
    fn install_cmd(&self, name: &str) -> Cmd;
    fn uninstall_cmd(&self, tool: &Tool) -> Cmd;
    /// System managers provide runtimes (node, python, cargo…) that language
    /// managers depend on, so they are installed first during import.
    fn is_system(&self) -> bool {
        false
    }
    /// Names of *every* installed package, including dependencies, used to
    /// decide what is really missing before an import. `None` means
    /// `list_installed` already covers everything (true for most language
    /// managers); system managers list only explicit installs there.
    fn list_present(&self) -> Option<Result<Vec<String>>> {
        None
    }
    /// Where installed packages came from, for packages that didn't come from
    /// this manager's default registry (name -> source). Saved in snapshots so
    /// `import` can reinstall the same thing (see `install_cmd_from`).
    fn sources(&self) -> Result<std::collections::BTreeMap<String, String>> {
        Ok(Default::default())
    }
    /// The command to install `name` from `source` (a value from `sources`),
    /// or why that can't be done here. Sources come from a snapshot file that
    /// may have been edited or shared, so implementations must validate them.
    fn install_cmd_from(&self, name: &str, source: &str) -> std::result::Result<Cmd, String> {
        let _ = source;
        Ok(self.install_cmd(name))
    }
    /// Canonical form used to compare names (e.g. snapshot vs installed).
    fn normalize_name(&self, name: &str) -> String {
        name.to_string()
    }
}

/// Every package manager lazypkg knows about: the Rust implementations, then
/// the built-in TOML definitions, then the user's own definitions from
/// `~/.config/lazypkg/managers/`. A later definition with the same name
/// replaces an earlier one, so users can override any built-in manager.
pub fn all_managers() -> Vec<Arc<dyn PackageManager>> {
    let mut managers: Vec<Arc<dyn PackageManager>> = vec![
        Arc::new(cargo::CargoManager::new()),
        Arc::new(dnf::DnfManager::new()),
        Arc::new(pipx::PipxManager::new()),
        Arc::new(pip::PipManager::new()),
        Arc::new(npm::NpmManager::new()),
        Arc::new(pnpm::PnpmManager::new()),
        Arc::new(uv::UvManager::new()),
    ];
    let defs = declarative::builtin_defs()
        .into_iter()
        .chain(declarative::user_defs().0);
    for def in defs {
        let manager: Arc<dyn PackageManager> = Arc::new(declarative::DeclarativeManager::new(def));
        match managers.iter().position(|m| m.name() == manager.name()) {
            Some(i) => managers[i] = manager,
            None => managers.push(manager),
        }
    }
    // AUR goes right after pacman, unless the user defined their own "aur".
    if !managers.iter().any(|m| m.name() == "aur") {
        let at = managers
            .iter()
            .position(|m| m.name() == "pacman")
            .map_or(managers.len(), |i| i + 1);
        managers.insert(at, Arc::new(aur::AurManager::new()));
    }
    managers
}

/// Problems loading the user's manager definitions, to show to the user.
pub fn manager_warnings() -> Vec<String> {
    declarative::user_defs().1
}

/// Check that a package name (e.g. from a snapshot file) is safe to pass to a
/// package manager. Names are always passed as a single argument, never via a
/// shell, but a leading `-` would still be read as an *option*
/// (`--index-url=https://evil`), so it is rejected.
pub fn validate_package_name(name: &str) -> std::result::Result<(), &'static str> {
    if name.is_empty() {
        return Err("empty name");
    }
    if name.starts_with('-') {
        return Err("names may not start with '-'");
    }
    if name.len() > 214 {
        return Err("name is too long");
    }
    if name.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("names may not contain spaces or control characters");
    }
    Ok(())
}

/// Run a listing command and return stdout, tolerating a non-zero exit when the
/// tool still printed output (npm/pnpm do this when a global package is broken).
pub(crate) fn list_output(cmd: &Cmd) -> Result<String> {
    let out = crate::exec::run_captured(cmd, Some(crate::exec::LIST_TIMEOUT))?;
    if !out.status.success() && out.stdout.trim().is_empty() {
        let err = out
            .stderr
            .lines()
            .map(str::trim)
            .rfind(|l| !l.is_empty())
            .unwrap_or("no output");
        anyhow::bail!("`{}` failed: {}", cmd.display(), err);
    }
    Ok(out.stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_name_validation() {
        for ok in [
            "ripgrep",
            "@biomejs/biome",
            "python3-requests",
            "black[d]",
            "g++",
            "pkg==1.0",
        ] {
            assert!(validate_package_name(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "-rf",
            "--index-url=https://evil",
            "two words",
            "tab\tname",
            "nl\nname",
        ] {
            assert!(validate_package_name(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn manager_names_are_unique() {
        let managers = all_managers();
        let mut names: Vec<_> = managers.iter().map(|m| m.name().to_string()).collect();
        let total = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), total);
        assert!(names.contains(&"pacman".to_string()));
    }

    #[test]
    fn aur_is_listed_right_after_pacman() {
        let names: Vec<_> = all_managers()
            .iter()
            .map(|m| m.name().to_string())
            .collect();
        let pacman = names.iter().position(|n| n == "pacman").unwrap();
        assert_eq!(names.get(pacman + 1).map(String::as_str), Some("aur"));
    }
}
