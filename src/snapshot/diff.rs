//! `lazypkg diff`: compare this machine with a snapshot without changing
//! anything. Shows what `import` would install and what the next `export`
//! would add.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use crate::managers::{all_managers, validate_package_name, PackageManager};
use crate::snapshot::export::{list_all_managers, Listing};
use crate::snapshot::import::missing_tools;
use crate::snapshot::Snapshot;

/// Differences for one package manager.
#[derive(Debug, PartialEq, Eq)]
pub struct ManagerDiff {
    pub manager: String,
    /// In the snapshot but not installed here: what `import` would install.
    pub missing_here: Vec<String>,
    /// Installed here but not in the snapshot: what the next `export` would add.
    pub only_here: Vec<String>,
}

#[derive(Debug, Default)]
pub struct DiffReport {
    /// Only managers with at least one difference, sorted by name.
    pub managers: Vec<ManagerDiff>,
    /// (manager, reason) for managers that couldn't be compared. These are
    /// never reported as "everything missing": that would be a guess.
    pub skipped: Vec<(String, String)>,
}

impl DiffReport {
    pub fn missing_count(&self) -> usize {
        self.managers.iter().map(|m| m.missing_here.len()).sum()
    }

    pub fn only_here_count(&self) -> usize {
        self.managers.iter().map(|m| m.only_here.len()).sum()
    }
}

pub fn compute_diff(snapshot: &Snapshot) -> DiffReport {
    diff_with(snapshot, &all_managers(), list_all_managers())
}

/// The comparison itself, separated from listing so it can be tested without
/// running any package manager.
fn diff_with(
    snapshot: &Snapshot,
    managers: &[Arc<dyn PackageManager>],
    listings: Vec<(String, Listing)>,
) -> DiffReport {
    let listings: HashMap<String, Listing> = listings.into_iter().collect();
    let mut report = DiffReport::default();

    // Every manager in the snapshot, plus every manager with packages here.
    let mut names: BTreeSet<&str> = snapshot.packages.keys().map(String::as_str).collect();
    names.extend(listings.iter().filter_map(|(name, listing)| match listing {
        Listing::Listed(tools) if !tools.is_empty() => Some(name.as_str()),
        Listing::Failed(_) => Some(name.as_str()),
        _ => None,
    }));

    for name in names {
        let snapshot_tools = snapshot
            .packages
            .get(name)
            .map(|m| m.tools.as_slice())
            .unwrap_or_default();
        let in_snapshot = snapshot_tools.iter().any(|t| !t.trim().is_empty());
        let mut skip = |reason: String| report.skipped.push((name.to_string(), reason));

        let Some(manager) = managers.iter().find(|m| m.name() == name) else {
            if in_snapshot {
                skip("not supported by this version of lazypkg".to_string());
            }
            continue;
        };
        let installed = match listings.get(name) {
            Some(Listing::Listed(tools)) => tools,
            Some(Listing::Failed(err)) => {
                skip(format!("could not list installed packages: {}", err));
                continue;
            }
            Some(Listing::Unavailable) | None => {
                if in_snapshot {
                    skip(format!("{} is not installed on this machine", name));
                }
                continue;
            }
        };

        // Same rule as import: never treat an option-like name as a package.
        let mut wanted = Vec::new();
        for tool in snapshot_tools.iter().map(|t| t.trim()) {
            match validate_package_name(tool) {
                Ok(()) => wanted.push(tool.to_string()),
                Err(_) if tool.is_empty() => {}
                Err(reason) => skip(format!(
                    "'{}' is not a valid package name ({})",
                    tool, reason
                )),
            }
        }

        let missing_here = missing_tools(manager.as_ref(), &wanted, installed);
        let wanted_keys: HashSet<String> =
            wanted.iter().map(|t| manager.normalize_name(t)).collect();
        let only_here: Vec<String> = installed
            .iter()
            .filter(|t| !wanted_keys.contains(&manager.normalize_name(t)))
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();

        if !missing_here.is_empty() || !only_here.is_empty() {
            report.managers.push(ManagerDiff {
                manager: name.to_string(),
                missing_here,
                only_here,
            });
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::managers::{cargo::CargoManager, pipx::PipxManager};
    use crate::snapshot::ManagerSnapshot;

    fn managers() -> Vec<Arc<dyn PackageManager>> {
        vec![Arc::new(CargoManager::new()), Arc::new(PipxManager::new())]
    }

    fn snapshot(entries: &[(&str, &[&str])]) -> Snapshot {
        let mut snap = Snapshot::default();
        for (manager, tools) in entries {
            snap.packages.insert(
                manager.to_string(),
                ManagerSnapshot {
                    tools: tools.iter().map(|t| t.to_string()).collect(),
                },
            );
        }
        snap
    }

    fn listed(manager: &str, tools: &[&str]) -> (String, Listing) {
        (
            manager.to_string(),
            Listing::Listed(tools.iter().map(|t| t.to_string()).collect()),
        )
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn reports_both_directions() {
        let snap = snapshot(&[("cargo", &["bat", "ripgrep"])]);
        let report = diff_with(&snap, &managers(), vec![listed("cargo", &["fd", "bat"])]);
        assert_eq!(
            report.managers,
            vec![ManagerDiff {
                manager: "cargo".into(),
                missing_here: strings(&["ripgrep"]),
                only_here: strings(&["fd"]),
            }]
        );
        assert_eq!((report.missing_count(), report.only_here_count()), (1, 1));
        assert!(report.skipped.is_empty());
    }

    #[test]
    fn identical_machine_has_no_differences() {
        let snap = snapshot(&[("cargo", &["bat"])]);
        let report = diff_with(&snap, &managers(), vec![listed("cargo", &["bat"])]);
        assert!(report.managers.is_empty() && report.skipped.is_empty());
    }

    #[test]
    fn compares_python_names_case_insensitively() {
        let snap = snapshot(&[("pipx", &["Black", "online_judge_tools"])]);
        let report = diff_with(
            &snap,
            &managers(),
            vec![listed("pipx", &["black", "online-judge-tools"])],
        );
        assert!(report.managers.is_empty(), "{:?}", report.managers);
    }

    #[test]
    fn managers_missing_from_the_snapshot_are_all_only_here() {
        let snap = snapshot(&[]);
        let report = diff_with(&snap, &managers(), vec![listed("pipx", &["httpie"])]);
        assert_eq!(report.managers[0].manager, "pipx");
        assert_eq!(report.managers[0].only_here, strings(&["httpie"]));
        assert!(report.managers[0].missing_here.is_empty());
    }

    #[test]
    fn a_failed_listing_is_skipped_not_reported_as_missing() {
        let snap = snapshot(&[("cargo", &["bat", "ripgrep"])]);
        let report = diff_with(
            &snap,
            &managers(),
            vec![("cargo".into(), Listing::Failed("boom".into()))],
        );
        assert!(report.managers.is_empty());
        assert_eq!(report.skipped.len(), 1);
        assert!(report.skipped[0].1.contains("boom"));
    }

    #[test]
    fn unavailable_and_unknown_managers_are_skipped_only_if_in_the_snapshot() {
        let snap = snapshot(&[("cargo", &["bat"]), ("nosuch", &["x"])]);
        let listings = vec![
            ("cargo".into(), Listing::Unavailable),
            ("pipx".into(), Listing::Unavailable),
        ];
        let report = diff_with(&snap, &managers(), listings);
        let skipped: Vec<&str> = report.skipped.iter().map(|(m, _)| m.as_str()).collect();
        assert_eq!(skipped, ["cargo", "nosuch"]);
        assert!(report.managers.is_empty());
    }

    #[test]
    fn option_like_names_are_skipped_not_missing() {
        let snap = snapshot(&[("cargo", &["bat", "--index-url=https://evil"])]);
        let report = diff_with(&snap, &managers(), vec![listed("cargo", &["bat"])]);
        assert!(report.managers.is_empty());
        assert_eq!(report.skipped.len(), 1);
        assert!(report.skipped[0].1.contains("not a valid package name"));
    }
}
