use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::path::PathBuf;

use super::{PackageManager, Tool};
use crate::exec::Cmd;

pub struct CargoManager;

impl CargoManager {
    pub fn new() -> Self {
        CargoManager
    }

    fn crates_toml_path() -> Option<PathBuf> {
        // First try CARGO_HOME (ignore it if set but empty)
        if let Ok(cargo_home) = std::env::var("CARGO_HOME") {
            if !cargo_home.is_empty() {
                return Some(PathBuf::from(cargo_home).join(".crates.toml"));
            }
        }
        // Fall back to HOME
        std::env::var("HOME").ok().map(|h| {
            std::path::PathBuf::from(h)
                .join(".cargo")
                .join(".crates.toml")
        })
    }

    /// The source part of a crates.toml key: `"name version (SOURCE)"`.
    fn parse_crate_source(key: &str) -> Option<&str> {
        let (_, rest) = key.split_once(" (")?;
        rest.strip_suffix(')')
    }

    /// Keys of the `[v1]` table in `~/.cargo/.crates.toml` (one per installed
    /// crate). A missing file means nothing is installed.
    fn read_crate_keys() -> Result<Vec<String>> {
        let path = Self::crates_toml_path().context("Could not determine HOME directory")?;
        let contents = match std::fs::read_to_string(&path) {
            Ok(c) => c,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => {
                return Err(
                    anyhow::Error::from(e).context(format!("Failed to read {}", path.display()))
                )
            }
        };
        let doc: toml::Value = contents
            .parse::<toml::Value>()
            .context("Failed to parse .crates.toml")?;
        Ok(doc
            .get("v1")
            .and_then(|v| v.as_table())
            .map(|t| t.keys().cloned().collect())
            .unwrap_or_default())
    }

    /// Parse a crates.toml key of the form `"name version (registry...)"` into (name, version).
    fn parse_crate_key(key: &str) -> Option<(String, Option<String>)> {
        let mut parts = key.splitn(3, ' ');
        let name = parts.next()?.to_string();
        let version = parts.next().map(|v| v.to_string());
        Some((name, version))
    }
}

impl PackageManager for CargoManager {
    fn name(&self) -> &str {
        "cargo"
    }

    fn icon(&self) -> &str {
        "🦀"
    }

    fn is_available(&self) -> bool {
        crate::exec::which("cargo").is_some()
    }

    fn list_installed(&self) -> Result<Vec<Tool>> {
        let mut tools = Vec::new();
        for key in Self::read_crate_keys()? {
            if let Some((name, version)) = Self::parse_crate_key(&key) {
                tools.push(Tool {
                    name,
                    version,
                    manager: "cargo".to_string(),
                });
            }
        }

        tools.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(tools)
    }

    fn uninstall_cmd(&self, tool: &Tool) -> Cmd {
        Cmd::new("cargo", &["uninstall", tool.name.as_str()])
    }

    fn install_cmd(&self, name: &str) -> Cmd {
        // --locked: build with the dependency versions the author published,
        // which is far more likely to succeed on a fresh machine.
        Cmd::new("cargo", &["install", "--locked", name])
    }

    /// Crates that weren't installed from crates.io (git, local path, other
    /// registries), with their source as cargo recorded it.
    fn sources(&self) -> Result<BTreeMap<String, String>> {
        let mut sources = BTreeMap::new();
        for key in Self::read_crate_keys()? {
            let (Some((name, _)), Some(source)) =
                (Self::parse_crate_key(&key), Self::parse_crate_source(&key))
            else {
                continue;
            };
            if !is_crates_io(source) {
                sources.insert(name, source.to_string());
            }
        }
        Ok(sources)
    }

    fn install_cmd_from(&self, name: &str, source: &str) -> std::result::Result<Cmd, String> {
        let mut args = vec!["install".to_string(), "--locked".to_string()];
        args.extend(source_args(source)?);
        args.push(name.to_string());
        Ok(Cmd::new("cargo", &args))
    }
}

/// crates.io, through either the git or the sparse index.
fn is_crates_io(source: &str) -> bool {
    matches!(
        source,
        "registry+https://github.com/rust-lang/crates.io-index" | "sparse+https://index.crates.io/"
    )
}

/// `cargo install` arguments that reinstall from `source`, a crates.toml
/// source such as `git+https://github.com/x/y?branch=dev#<commit>`. The commit
/// after `#` is ignored: you get the same branch/tag/rev you installed from.
/// Only https git URLs are accepted, because the value comes from a snapshot
/// file that may have been shared or edited.
fn source_args(source: &str) -> std::result::Result<Vec<String>, String> {
    if is_crates_io(source) {
        return Ok(vec![]);
    }
    if source.starts_with("path+") {
        return Err("installed from a local folder, which doesn't exist on this machine".into());
    }
    if source.starts_with("registry+") || source.starts_with("sparse+") {
        return Err(format!(
            "installed from another registry ({}), not supported yet",
            source
        ));
    }
    let Some(git) = source.strip_prefix("git+") else {
        return Err(format!("unknown source '{}'", source));
    };
    let git = git.split('#').next().unwrap_or_default();
    let (url, query) = git.split_once('?').unwrap_or((git, ""));
    let safe = |v: &str| {
        !v.is_empty()
            && !v.starts_with('-')
            && !v.chars().any(|c| c.is_whitespace() || c.is_control())
    };
    if !url.starts_with("https://") || !safe(url) {
        return Err(format!(
            "only https:// git sources are installed, not '{}'",
            url
        ));
    }
    let mut args = vec!["--git".to_string(), url.to_string()];
    if !query.is_empty() {
        let (key, value) = query.split_once('=').unwrap_or((query, ""));
        if !matches!(key, "branch" | "tag" | "rev") || !safe(value) {
            return Err(format!("unsupported git source option '{}'", query));
        }
        args.push(format!("--{}", key));
        args.push(value.to_string());
    }
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_is_read_from_the_key() {
        let key = "mytool 0.1.0 (git+https://github.com/x/mytool?branch=dev#abc123)";
        assert_eq!(
            CargoManager::parse_crate_source(key),
            Some("git+https://github.com/x/mytool?branch=dev#abc123")
        );
        assert_eq!(CargoManager::parse_crate_source("mytool 1.0.0"), None);
    }

    #[test]
    fn crates_io_sources_need_no_extra_arguments() {
        assert!(is_crates_io("sparse+https://index.crates.io/"));
        assert_eq!(
            source_args("registry+https://github.com/rust-lang/crates.io-index"),
            Ok(vec![])
        );
    }

    #[test]
    fn git_sources_follow_the_branch_tag_or_rev_installed_from() {
        let args = |s: &str| source_args(s).unwrap().join(" ");
        assert_eq!(
            args("git+https://github.com/x/y#abc"),
            "--git https://github.com/x/y"
        );
        assert_eq!(
            args("git+https://github.com/x/y?branch=dev#abc"),
            "--git https://github.com/x/y --branch dev"
        );
        assert_eq!(
            args("git+https://github.com/x/y?tag=v1.2#abc"),
            "--git https://github.com/x/y --tag v1.2"
        );
        assert_eq!(
            args("git+https://github.com/x/y?rev=abc1234#abc"),
            "--git https://github.com/x/y --rev abc1234"
        );
    }

    #[test]
    fn unsafe_or_unsupported_sources_are_refused() {
        for bad in [
            "path+file:///home/me/proj",
            "registry+https://my-company.example/index",
            "git+http://insecure.example/y",
            "git+ssh://git@github.com/x/y",
            "git+https://github.com/x/y?branch=--upload-pack=evil",
            "git+https://github.com/x/y?foo=bar",
            "something-else",
        ] {
            assert!(source_args(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn install_from_git_source() {
        let cmd = CargoManager
            .install_cmd_from("mytool", "git+https://github.com/x/mytool?branch=dev#abc")
            .unwrap();
        assert_eq!(
            cmd.display(),
            "cargo install --locked --git https://github.com/x/mytool --branch dev mytool"
        );
        assert!(CargoManager
            .install_cmd_from("mytool", "path+file:///x")
            .is_err());
    }

    #[test]
    fn test_parse_crate_key_with_registry() {
        let key = "tokei 12.1.2 (registry+https://github.com/rust-lang/crates.io-index)";
        let (name, version) = CargoManager::parse_crate_key(key).unwrap();
        assert_eq!(name, "tokei");
        assert_eq!(version, Some("12.1.2".to_string()));
    }

    #[test]
    fn test_parse_crate_key_ripgrep() {
        let key = "ripgrep 14.1.1 (registry+https://github.com/rust-lang/crates.io-index)";
        let (name, version) = CargoManager::parse_crate_key(key).unwrap();
        assert_eq!(name, "ripgrep");
        assert_eq!(version, Some("14.1.1".to_string()));
    }

    #[test]
    fn test_parse_crate_key_no_registry() {
        // Minimal key with just name and version
        let key = "mytool 1.0.0";
        let (name, version) = CargoManager::parse_crate_key(key).unwrap();
        assert_eq!(name, "mytool");
        assert_eq!(version, Some("1.0.0".to_string()));
    }

    #[test]
    fn test_parse_crate_key_name_only() {
        let key = "sometool";
        let (name, version) = CargoManager::parse_crate_key(key).unwrap();
        assert_eq!(name, "sometool");
        assert_eq!(version, None);
    }

    #[test]
    fn test_list_installed_parses_toml() {
        let toml_content = r#"
[v1]
"tokei 12.1.2 (registry+https://github.com/rust-lang/crates.io-index)" = []
"ripgrep 14.1.1 (registry+https://github.com/rust-lang/crates.io-index)" = ["dep1"]
"#;
        let doc: toml::Value = toml_content.parse().unwrap();
        let v1 = doc.get("v1").and_then(|v| v.as_table()).unwrap();

        let mut tools: Vec<(String, Option<String>)> = v1
            .keys()
            .filter_map(|k| CargoManager::parse_crate_key(k))
            .collect();
        tools.sort_by(|a, b| a.0.cmp(&b.0));

        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0].0, "ripgrep");
        assert_eq!(tools[0].1, Some("14.1.1".to_string()));
        assert_eq!(tools[1].0, "tokei");
        assert_eq!(tools[1].1, Some("12.1.2".to_string()));
    }
}
