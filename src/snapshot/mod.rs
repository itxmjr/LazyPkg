use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub mod diff;
pub mod export;
pub mod import;
pub mod translate;

/// On-disk snapshot (`~/.config/lazypkg/snapshot.toml`).
///
/// `BTreeMap` keeps manager keys in a stable order so the file produces clean
/// diffs when it is committed to a dotfiles repository. Every section has a
/// default so hand-written or older files still load.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Snapshot {
    #[serde(default)]
    pub meta: SnapshotMeta,
    #[serde(default)]
    pub packages: BTreeMap<String, ManagerSnapshot>,
    /// Your own package-name translations between system managers, used when
    /// importing on another distro, e.g. `[map.fd]` `pacman = "fd"`,
    /// `apt = "fd-find"`. Kept as-is when the snapshot is exported again.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub map: BTreeMap<String, translate::Entry>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct SnapshotMeta {
    /// RFC 3339 UTC timestamp (older versions wrote unix seconds; both load).
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub hostname: String,
    #[serde(default)]
    pub lazypkg_version: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ManagerSnapshot {
    #[serde(default)]
    pub tools: Vec<String>,
    /// Where packages came from, for the ones that didn't come from the
    /// manager's default registry, e.g. `mytool = "git+https://…"` for a crate
    /// installed with `cargo install --git`. Used to reinstall the same thing.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sources: BTreeMap<String, String>,
}
