//! Translate package names between system package managers, so a snapshot
//! taken on one distro can be imported on another: `fd` on Arch is `fd-find`
//! on Debian.
//!
//! Only names with a known equivalent are translated: from the snapshot's own
//! `[map]` section first, then the bundled `translations.toml`. Everything else
//! is reported as unresolved and never installed under a guessed name, which
//! also keeps distro-specific packages (kernels, bootloaders…) out.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::snapshot::Snapshot;

/// Managers whose names can be translated, in the order the target is chosen:
/// distro managers before Homebrew, which can also be installed on Linux.
pub const SYSTEM_MANAGERS: [&str; 4] = ["apt", "dnf", "pacman", "brew"];

const BUILTIN: &str = include_str!("translations.toml");

/// `manager -> package name` for one piece of software.
pub type Entry = BTreeMap<String, String>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    #[serde(default)]
    same_name: Vec<String>,
    #[serde(default)]
    names: BTreeMap<String, Entry>,
}

pub struct Translations {
    /// Searched in order, so earlier entries (the user's) win.
    entries: Vec<Entry>,
}

impl Translations {
    /// The bundled table. A test checks that it parses.
    pub fn builtin() -> Self {
        Self::parse(BUILTIN).expect("bundled translations.toml is valid")
    }

    fn parse(text: &str) -> Result<Self, toml::de::Error> {
        let table: Table = toml::from_str(text)?;
        let same = table.same_name.into_iter().map(|name| {
            SYSTEM_MANAGERS
                .iter()
                .map(|m| (m.to_string(), name.clone()))
                .collect()
        });
        Ok(Translations {
            entries: same.chain(table.names.into_values()).collect(),
        })
    }

    /// Put the snapshot's own `[map]` entries in front of the bundled ones.
    pub fn with_user_map(mut self, map: &BTreeMap<String, Entry>) -> Self {
        let mut entries: Vec<Entry> = map.values().cloned().collect();
        entries.append(&mut self.entries);
        self.entries = entries;
        self
    }

    /// The name of `name` (a `from` package) in the `to` manager, if known.
    pub fn translate(&self, from: &str, name: &str, to: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|e| e.get(from).is_some_and(|n| n == name) && e.contains_key(to))
            .and_then(|e| e.get(to))
            .map(String::as_str)
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct TranslationReport {
    /// The system manager on this machine that packages were moved to.
    pub target: Option<String>,
    /// (from manager, from name, to name)
    pub translated: Vec<(String, String, String)>,
    /// (manager, name) with no known equivalent in `target`.
    pub unresolved: Vec<(String, String)>,
}

impl TranslationReport {
    /// One skip reason per source manager, for import/diff summaries.
    pub fn skipped(&self) -> Vec<(String, String)> {
        let Some(target) = &self.target else {
            return Vec::new();
        };
        let mut by_manager: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (manager, name) in &self.unresolved {
            by_manager.entry(manager).or_default().push(name);
        }
        by_manager
            .into_iter()
            .map(|(manager, names)| {
                (
                    manager.to_string(),
                    format!(
                        "no known {} name for {} package(s), add them to [map] in the snapshot to install them: {}",
                        target,
                        names.len(),
                        names.join(", ")
                    ),
                )
            })
            .collect()
    }
}

/// Translate the packages of every system manager in `snapshot` that isn't
/// available here into the system manager that is, using the snapshot's
/// `[map]` and the bundled table. Changes only the in-memory snapshot.
pub fn apply(snapshot: &mut Snapshot) -> TranslationReport {
    let managers = crate::managers::all_managers();
    let available = |name: &str| {
        managers
            .iter()
            .any(|m| m.name() == name && m.is_available())
    };
    let table = Translations::builtin().with_user_map(&snapshot.map);
    translate_with(snapshot, &available, &table)
}

fn translate_with(
    snapshot: &mut Snapshot,
    available: &dyn Fn(&str) -> bool,
    table: &Translations,
) -> TranslationReport {
    let mut report = TranslationReport::default();
    let Some(target) = SYSTEM_MANAGERS.into_iter().find(|m| available(m)) else {
        return report; // no system manager here: nothing to translate into
    };

    let sources: Vec<String> = snapshot
        .packages
        .keys()
        .filter(|m| SYSTEM_MANAGERS.contains(&m.as_str()) && !available(m))
        .cloned()
        .collect();
    if sources.is_empty() {
        return report;
    }
    report.target = Some(target.to_string());

    for source in sources {
        let Some(packages) = snapshot.packages.remove(&source) else {
            continue;
        };
        for name in packages
            .tools
            .iter()
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
        {
            match table.translate(&source, name, target) {
                Some(translated) => {
                    let tools = &mut snapshot
                        .packages
                        .entry(target.to_string())
                        .or_default()
                        .tools;
                    if !tools.iter().any(|t| t == translated) {
                        tools.push(translated.to_string());
                    }
                    report.translated.push((
                        source.clone(),
                        name.to_string(),
                        translated.to_string(),
                    ));
                }
                None => report.unresolved.push((source.clone(), name.to_string())),
            }
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::ManagerSnapshot;

    fn snapshot(entries: &[(&str, &[&str])]) -> Snapshot {
        let mut snap = Snapshot::default();
        for (manager, tools) in entries {
            snap.packages.insert(
                manager.to_string(),
                ManagerSnapshot {
                    tools: tools.iter().map(|t| t.to_string()).collect(),
                    ..Default::default()
                },
            );
        }
        snap
    }

    fn only(managers: &'static [&'static str]) -> impl Fn(&str) -> bool {
        move |m| managers.contains(&m)
    }

    fn tools<'a>(snap: &'a Snapshot, manager: &str) -> Vec<&'a str> {
        snap.packages[manager]
            .tools
            .iter()
            .map(String::as_str)
            .collect()
    }

    #[test]
    fn bundled_table_is_valid_and_unambiguous() {
        let table: Table = toml::from_str(BUILTIN).expect("parses");
        let mut seen = std::collections::HashSet::new();
        let same = table.same_name.iter().flat_map(|n| {
            SYSTEM_MANAGERS
                .iter()
                .map(move |m| (m.to_string(), n.clone()))
        });
        let named = table.names.values().flat_map(|e| e.clone().into_iter());
        for (manager, name) in same.chain(named) {
            assert!(
                SYSTEM_MANAGERS.contains(&manager.as_str()),
                "unknown manager {manager}"
            );
            assert!(
                crate::managers::validate_package_name(&name).is_ok(),
                "{name}"
            );
            assert!(
                seen.insert((manager.clone(), name.clone())),
                "{manager}/{name} listed twice"
            );
        }
    }

    #[test]
    fn arch_snapshot_installs_on_debian() {
        let mut snap = snapshot(&[("pacman", &["fd", "git", "python", "linux", "grub"])]);
        let report = translate_with(&mut snap, &only(&["apt"]), &Translations::builtin());
        assert_eq!(report.target.as_deref(), Some("apt"));
        assert_eq!(tools(&snap, "apt"), ["fd-find", "git", "python3"]);
        assert!(!snap.packages.contains_key("pacman"));
        let unresolved: Vec<&str> = report.unresolved.iter().map(|(_, n)| n.as_str()).collect();
        assert_eq!(unresolved, ["linux", "grub"], "never guessed");
    }

    #[test]
    fn translated_names_merge_with_existing_target_packages() {
        let mut snap = snapshot(&[("pacman", &["fd"]), ("dnf", &["fd-find", "htop"])]);
        translate_with(&mut snap, &only(&["dnf"]), &Translations::builtin());
        assert_eq!(tools(&snap, "dnf"), ["fd-find", "htop"], "no duplicate");
    }

    #[test]
    fn nothing_changes_when_the_source_manager_is_available() {
        let mut snap = snapshot(&[("pacman", &["fd"])]);
        let report = translate_with(
            &mut snap,
            &only(&["pacman", "brew"]),
            &Translations::builtin(),
        );
        assert_eq!(report, TranslationReport::default());
        assert_eq!(tools(&snap, "pacman"), ["fd"]);
    }

    #[test]
    fn distro_managers_are_preferred_over_homebrew() {
        let mut snap = snapshot(&[("dnf", &["fd-find"])]);
        let report = translate_with(
            &mut snap,
            &only(&["brew", "pacman"]),
            &Translations::builtin(),
        );
        assert_eq!(report.target.as_deref(), Some("pacman"));
        assert_eq!(tools(&snap, "pacman"), ["fd"]);
    }

    #[test]
    fn user_map_wins_over_the_bundled_table() {
        let mut snap = snapshot(&[("pacman", &["fd", "my-tool"])]);
        let user: BTreeMap<String, Entry> = toml::from_str(
            "[mytool]\npacman = \"my-tool\"\napt = \"my-tool-deb\"\n[fd]\npacman = \"fd\"\napt = \"fd-custom\"\n",
        )
        .unwrap();
        let table = Translations::builtin().with_user_map(&user);
        translate_with(&mut snap, &only(&["apt"]), &table);
        assert_eq!(tools(&snap, "apt"), ["fd-custom", "my-tool-deb"]);
    }

    #[test]
    fn missing_equivalent_is_unresolved() {
        // build-tools has no dnf entry.
        let mut snap = snapshot(&[("pacman", &["base-devel"])]);
        let report = translate_with(&mut snap, &only(&["dnf"]), &Translations::builtin());
        assert_eq!(
            report.unresolved,
            [("pacman".to_string(), "base-devel".to_string())]
        );
        assert_eq!(report.skipped().len(), 1);
        assert!(report.skipped()[0].1.contains("base-devel"));
    }

    #[test]
    fn map_section_round_trips_through_the_snapshot_file() {
        let text = "[packages.pacman]\ntools = [\"my-tool\"]\n\n[map.mytool]\npacman = \"my-tool\"\napt = \"my-tool-deb\"\n";
        let snap: Snapshot = toml::from_str(text).unwrap();
        assert_eq!(snap.map["mytool"]["apt"], "my-tool-deb");
        let again: Snapshot = toml::from_str(&toml::to_string_pretty(&snap).unwrap()).unwrap();
        assert_eq!(again.map, snap.map);
        let empty = toml::to_string_pretty(&Snapshot::default()).unwrap();
        assert!(!empty.contains("map"), "no empty [map] section is written");
    }

    #[test]
    fn non_system_managers_are_never_translated() {
        let mut snap = snapshot(&[("aur", &["fd"]), ("cargo", &["fd-find"])]);
        let report = translate_with(&mut snap, &only(&["apt"]), &Translations::builtin());
        assert_eq!(report, TranslationReport::default());
    }
}
