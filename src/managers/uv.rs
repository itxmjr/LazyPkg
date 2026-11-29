//! Python command-line tools installed with `uv tool install`.

use anyhow::Result;

use super::pip::normalize_python_name;
use super::{list_output, PackageManager, Tool};
use crate::exec::Cmd;

pub struct UvManager;

impl UvManager {
    pub fn new() -> Self {
        UvManager
    }

    /// Parse `uv tool list`:
    ///
    /// ```text
    /// black v24.10.0
    /// - black
    /// - blackd
    /// ```
    ///
    /// Tool lines are `name vVERSION`; the indented `- …` lines are the
    /// executables each tool provides and are skipped, as are warnings.
    fn parse(output: &str) -> Vec<Tool> {
        let mut tools: Vec<Tool> = output
            .lines()
            .map(str::trim_end)
            .filter(|l| !l.is_empty() && !l.starts_with('-') && !l.starts_with(char::is_whitespace))
            .filter(|l| !l.starts_with("warning:") && !l.starts_with("No tools"))
            .filter_map(|line| {
                let mut cols = line.split_whitespace();
                let name = cols.next()?;
                let version = cols
                    .next()
                    .map(|v| v.strip_prefix('v').unwrap_or(v).to_string());
                Some(Tool {
                    name: name.to_string(),
                    version,
                    manager: "uv".to_string(),
                })
            })
            .collect();
        tools.sort_by(|a, b| a.name.cmp(&b.name));
        tools.dedup_by(|a, b| a.name == b.name);
        tools
    }
}

impl PackageManager for UvManager {
    fn name(&self) -> &str {
        "uv"
    }

    fn icon(&self) -> &str {
        "⚡"
    }

    fn is_available(&self) -> bool {
        crate::exec::which("uv").is_some()
    }

    fn list_installed(&self) -> Result<Vec<Tool>> {
        let stdout = list_output(&Cmd::new("uv", &["tool", "list"]))?;
        Ok(Self::parse(&stdout))
    }

    fn install_cmd(&self, name: &str) -> Cmd {
        Cmd::new("uv", &["tool", "install", name])
    }

    fn uninstall_cmd(&self, tool: &Tool) -> Cmd {
        Cmd::new("uv", &["tool", "uninstall", tool.name.as_str()])
    }

    fn normalize_name(&self, name: &str) -> String {
        normalize_python_name(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tools_and_skips_their_executables() {
        let tools = UvManager::parse(include_str!("../../tests/fixtures/uv/tool-list.txt"));
        let names: Vec<_> = tools.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            ["Tool-With_Caps", "example-formatter", "sample-linter"]
        );
        assert_eq!(tools[1].version.as_deref(), Some("24.10.0"));
        assert!(tools.iter().all(|t| t.manager == "uv"));
    }

    #[test]
    fn no_tools_and_warnings_are_not_packages() {
        assert!(UvManager::parse("No tools installed\n").is_empty());
        assert!(UvManager::parse("warning: something odd\n").is_empty());
    }

    #[test]
    fn names_compare_like_python_packages() {
        assert_eq!(UvManager.normalize_name("Tool-With_Caps"), "tool-with-caps");
    }

    #[test]
    fn commands_never_need_root() {
        let tool = Tool {
            name: "sample-linter".into(),
            version: None,
            manager: "uv".into(),
        };
        assert_eq!(
            UvManager.install_cmd("sample-linter").display(),
            "uv tool install sample-linter"
        );
        assert!(!UvManager.uninstall_cmd(&tool).will_elevate());
    }
}
