//! AUR (Arch User Repository) packages, installed with an AUR helper.
//!
//! The built-in `pacman` manager lists only packages from the official repos
//! (`pacman -Qen`). This one lists the explicitly installed *foreign* packages
//! (`pacman -Qem`), which on Arch almost always come from the AUR.

use anyhow::Result;

use super::declarative::{parse_list, Format};
use super::{list_output, PackageManager, Tool};
use crate::exec::{self, Cmd};

/// AUR helpers lazypkg can install with, in order of preference.
const HELPERS: [&str; 2] = ["paru", "yay"];

pub struct AurManager {
    /// The first helper found on PATH; `None` means AUR packages can't be
    /// installed here, so the manager reports itself as unavailable.
    helper: Option<&'static str>,
}

impl AurManager {
    pub fn new() -> Self {
        AurManager {
            helper: HELPERS.into_iter().find(|h| exec::which(h).is_some()),
        }
    }

    /// Parse `pacman -Qem` output: one `name version` pair per line.
    fn parse(output: &str) -> Vec<Tool> {
        parse_list("aur", Format::Columns, &[], output)
    }
}

impl PackageManager for AurManager {
    fn name(&self) -> &str {
        "aur"
    }

    fn icon(&self) -> &str {
        "🧩"
    }

    /// Needs pacman to list and a helper to install. Without a helper, import
    /// reports the manager as unavailable instead of failing on every package.
    fn is_available(&self) -> bool {
        self.helper.is_some() && exec::which("pacman").is_some()
    }

    fn is_system(&self) -> bool {
        true
    }

    fn list_installed(&self) -> Result<Vec<Tool>> {
        let stdout = list_output(&Cmd::new("pacman", &["-Qem"]))?;
        Ok(Self::parse(&stdout))
    }

    /// Repo packages count too: an AUR package may be provided from the repos
    /// on the new machine, and dependencies are never "missing".
    fn list_present(&self) -> Option<Result<Vec<String>>> {
        Some(list_output(&Cmd::new("pacman", &["-Qq"])).map(|out| lines(&out)))
    }

    /// AUR helpers run `sudo` themselves when needed and refuse to run as
    /// root, so this command is *not* marked as needing root.
    fn install_cmd(&self, name: &str) -> Cmd {
        Cmd::new(self.helper.unwrap_or(HELPERS[0]), &["-S", "--needed", name])
    }

    /// Removing an installed package doesn't need the helper; pacman does it.
    fn uninstall_cmd(&self, tool: &Tool) -> Cmd {
        Cmd::new("pacman", &["-Rs", tool.name.as_str()]).with_root(true)
    }
}

fn lines(output: &str) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_helper(helper: &'static str) -> AurManager {
        AurManager {
            helper: Some(helper),
        }
    }

    #[test]
    fn parses_pacman_foreign_packages() {
        let tools = AurManager::parse(include_str!("../../tests/fixtures/aur/Qem.txt"));
        let names: Vec<_> = tools.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["example-bin", "sample-git", "visual-tool", "yay"]);
        assert_eq!(tools[1].version.as_deref(), Some("r123.abc1234-1"));
        assert!(tools.iter().all(|t| t.manager == "aur"));
    }

    #[test]
    fn empty_output_means_no_packages() {
        assert!(AurManager::parse("").is_empty());
    }

    #[test]
    fn installs_with_the_helper_without_sudo() {
        let cmd = with_helper("yay").install_cmd("sample-git");
        assert_eq!(cmd.display(), "yay -S --needed sample-git");
        assert!(!cmd.will_elevate(), "helpers call sudo themselves");
    }

    #[test]
    fn uninstalls_with_pacman_as_root() {
        let tool = Tool {
            name: "sample-git".into(),
            version: None,
            manager: "aur".into(),
        };
        let cmd = with_helper("paru").uninstall_cmd(&tool);
        assert!(cmd.display().ends_with("pacman -Rs sample-git"));
        // Marked as needing root (elevates unless we already are root).
        assert_eq!(cmd.will_elevate(), !crate::exec::is_root());
    }

    #[test]
    fn unavailable_without_a_helper() {
        assert!(!AurManager { helper: None }.is_available());
    }
}
