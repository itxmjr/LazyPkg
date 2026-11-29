use super::CheatsheetProvider;
use anyhow::Result;
use std::path::PathBuf;

pub struct TldrProvider;

impl TldrProvider {
    pub fn new() -> Self {
        TldrProvider
    }
}

impl CheatsheetProvider for TldrProvider {
    fn fetch(&self, tool_name: &str) -> Result<Option<String>> {
        // Check tealdeer local cache first (avoids network call)
        if let Some(content) = check_local_cache(tool_name) {
            return Ok(Some(content));
        }

        // Fall back to fetching from GitHub
        fetch_from_github(tool_name)
    }
}

/// tldr-pages folders to look in, in order: pages for every platform, then
/// pages for this one (`osx` on macOS, `linux` elsewhere).
fn page_dirs() -> [&'static str; 2] {
    page_dirs_for(std::env::consts::OS)
}

fn page_dirs_for(os: &str) -> [&'static str; 2] {
    let platform = match os {
        "macos" => "osx",
        _ => "linux",
    };
    ["common", platform]
}

/// Where tealdeer may already have pages, so we can skip the network. Its
/// cache lives in `~/.cache` on Linux and `~/Library/Caches` on macOS; older
/// versions used `~/.local/share` and a flat layout.
fn tealdeer_cache_paths(tool_name: &str) -> Vec<PathBuf> {
    let file = format!("{}.md", tool_name);
    let mut roots = Vec::new();
    if let Some(cache_home) = crate::paths::cache_home() {
        roots.push(cache_home.join("tealdeer"));
    }
    if cfg!(target_os = "macos") {
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            roots.push(home.join("Library").join("Caches").join("tealdeer"));
        }
    }
    if let Some(data_home) = crate::paths::data_home() {
        roots.push(data_home.join("tealdeer"));
    }

    let mut paths = Vec::new();
    for root in &roots {
        for pages in ["pages", "pages.en"] {
            let base = root.join("tldr-pages").join(pages);
            paths.extend(page_dirs().iter().map(|dir| base.join(dir).join(&file)));
        }
    }
    // Very old tealdeer versions stored pages flat in the cache directory.
    paths.extend(roots.first().map(|root| root.join(&file)));
    paths
}

/// Where lazypkg caches a downloaded tldr page. `None` if the name isn't a
/// safe page name or no cache directory can be determined.
pub fn lazypkg_cache_path(tool_name: &str) -> Option<PathBuf> {
    let name = super::page_name(tool_name)?;
    Some(
        crate::paths::cache_dir()?
            .join("cheatsheets")
            .join(format!("{}.md", name)),
    )
}

fn check_local_cache(tool_name: &str) -> Option<String> {
    // Check our own cache first
    if let Some(lazy_path) = lazypkg_cache_path(tool_name) {
        if let Ok(content) = std::fs::read_to_string(&lazy_path) {
            return Some(content);
        }
    }

    for path in tealdeer_cache_paths(tool_name) {
        match std::fs::read_to_string(&path) {
            Ok(content) => return Some(content),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => continue,
        }
    }
    None
}

fn save_to_cache(tool_name: &str, content: &str) {
    let Some(path) = lazypkg_cache_path(tool_name) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, content);
}

fn fetch_from_github(tool_name: &str) -> Result<Option<String>> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()?;

    for dir in page_dirs() {
        let url = format!(
            "https://raw.githubusercontent.com/tldr-pages/tldr/main/pages/{}/{}.md",
            dir, tool_name
        );
        let response = client.get(&url).send()?;
        if response.status().is_success() {
            let text = response.text()?;
            save_to_cache(tool_name, &text);
            return Ok(Some(text));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_uses_osx_pages_and_everything_else_linux() {
        assert_eq!(page_dirs_for("macos"), ["common", "osx"]);
        assert_eq!(page_dirs_for("linux"), ["common", "linux"]);
        assert_eq!(page_dirs_for("freebsd"), ["common", "linux"]);
    }

    #[test]
    fn tealdeer_paths_cover_this_platform() {
        let paths = tealdeer_cache_paths("tar");
        let platform = page_dirs()[1];
        assert!(paths
            .iter()
            .any(|p| p.ends_with(format!("pages/{}/tar.md", platform))));
        assert!(paths.iter().any(|p| p.ends_with("pages.en/common/tar.md")));
    }
}
