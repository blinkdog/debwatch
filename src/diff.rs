// diff.rs
// Copyright 2026 Patrick Meade.
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published
// by the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

use crate::event::{ChangeCause, EventContext, EventDraft, EventKind, PackageType};
use crate::model::{BinaryPackageRecord, Snapshot};

pub fn diff_snapshots(previous: Option<&Snapshot>, current: &Snapshot) -> Vec<EventDraft> {
    let mut events = Vec::new();

    diff_sources(previous, current, &mut events);
    diff_binaries(previous, current, &mut events);

    events
}

fn diff_sources(previous: Option<&Snapshot>, current: &Snapshot, events: &mut Vec<EventDraft>) {
    let empty = std::collections::BTreeMap::new();
    let previous_packages = previous
        .map(|snapshot| &snapshot.source_packages)
        .unwrap_or(&empty);

    for (name, package) in &current.source_packages {
        match previous_packages.get(name) {
            None => events.push(EventDraft {
                kind: EventKind::SourcePackageDiscovered,
                package_type: PackageType::Source,
                package_name: name.clone(),
                architecture: None,
                old_version: None,
                new_version: Some(package.version.clone()),
                context: EventContext {
                    change: ChangeCause::Added,
                    source_name: Some(name.clone()),
                    source_version: Some(package.version.clone()),
                    architecture: None,
                },
            }),
            Some(previous_package) if previous_package != package => {
                events.push(EventDraft {
                    kind: EventKind::SourcePackageUpdated,
                    package_type: PackageType::Source,
                    package_name: name.clone(),
                    architecture: None,
                    old_version: Some(previous_package.version.clone()),
                    new_version: Some(package.version.clone()),
                    context: EventContext {
                        change: if previous_package.version != package.version {
                            ChangeCause::VersionChanged
                        } else {
                            ChangeCause::MetadataChanged
                        },
                        source_name: Some(name.clone()),
                        source_version: Some(package.version.clone()),
                        architecture: None,
                    },
                });
            }
            Some(_) => {}
        }
    }

    for (name, package) in previous_packages {
        if !current.source_packages.contains_key(name) {
            events.push(EventDraft {
                kind: EventKind::SourcePackageRemoved,
                package_type: PackageType::Source,
                package_name: name.clone(),
                architecture: None,
                old_version: Some(package.version.clone()),
                new_version: None,
                context: EventContext {
                    change: ChangeCause::Removed,
                    source_name: Some(name.clone()),
                    source_version: Some(package.version.clone()),
                    architecture: None,
                },
            });
        }
    }
}

fn diff_binaries(previous: Option<&Snapshot>, current: &Snapshot, events: &mut Vec<EventDraft>) {
    let empty = std::collections::BTreeMap::new();
    let previous_packages = previous
        .map(|snapshot| &snapshot.binary_packages)
        .unwrap_or(&empty);

    for (key, package) in &current.binary_packages {
        match previous_packages.get(key) {
            None => events.push(binary_added(package)),
            Some(previous_package) if previous_package != package => {
                events.push(binary_updated(previous_package, package))
            }
            Some(_) => {}
        }
    }

    for (key, package) in previous_packages {
        if !current.binary_packages.contains_key(key) {
            events.push(EventDraft {
                kind: EventKind::BinaryPackageRemoved,
                package_type: PackageType::Binary,
                package_name: package.name.clone(),
                architecture: Some(package.architecture.clone()),
                old_version: Some(package.version.clone()),
                new_version: None,
                context: EventContext {
                    change: ChangeCause::Removed,
                    source_name: Some(package.source_name.clone()),
                    source_version: package.source_version.clone(),
                    architecture: Some(package.architecture.clone()),
                },
            });
        }
    }
}

fn binary_added(package: &BinaryPackageRecord) -> EventDraft {
    EventDraft {
        kind: EventKind::BinaryPackageDiscovered,
        package_type: PackageType::Binary,
        package_name: package.name.clone(),
        architecture: Some(package.architecture.clone()),
        old_version: None,
        new_version: Some(package.version.clone()),
        context: EventContext {
            change: ChangeCause::Added,
            source_name: Some(package.source_name.clone()),
            source_version: package.source_version.clone(),
            architecture: Some(package.architecture.clone()),
        },
    }
}

fn binary_updated(
    previous_package: &BinaryPackageRecord,
    package: &BinaryPackageRecord,
) -> EventDraft {
    EventDraft {
        kind: EventKind::BinaryPackageUpdated,
        package_type: PackageType::Binary,
        package_name: package.name.clone(),
        architecture: Some(package.architecture.clone()),
        old_version: Some(previous_package.version.clone()),
        new_version: Some(package.version.clone()),
        context: EventContext {
            change: if previous_package.version != package.version {
                ChangeCause::VersionChanged
            } else {
                ChangeCause::MetadataChanged
            },
            source_name: Some(package.source_name.clone()),
            source_version: package.source_version.clone(),
            architecture: Some(package.architecture.clone()),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use chrono::Utc;

    use super::diff_snapshots;
    use crate::event::{ChangeCause, EventKind};
    use crate::model::{
        BinaryPackageRecord, ReleaseMetadata, RepositoryConfig, Snapshot, SourcePackageRecord,
    };

    #[test]
    fn emits_expected_events_for_add_update_remove() {
        let repository = RepositoryConfig {
            name: "mint".to_string(),
            base_url: "https://example.invalid".to_string(),
            distribution: "xia".to_string(),
            component: "main".to_string(),
            architecture: "arm64".to_string(),
        };

        let previous = Snapshot {
            repository: repository.clone(),
            captured_at: Utc::now(),
            release: empty_release(),
            source_packages: BTreeMap::from([(
                "alpha".to_string(),
                SourcePackageRecord {
                    name: "alpha".to_string(),
                    version: "1.0".to_string(),
                    binaries: vec![],
                    directory: None,
                    checksums_sha256: vec![],
                    build_depends: vec![],
                    raw_fields: BTreeMap::new(),
                },
            )]),
            binary_packages: BTreeMap::from([(
                "alpha-bin:arm64".to_string(),
                BinaryPackageRecord {
                    name: "alpha-bin".to_string(),
                    version: "1.0".to_string(),
                    architecture: "arm64".to_string(),
                    source_name: "alpha".to_string(),
                    source_version: Some("1.0".to_string()),
                    filename: None,
                    sha256: None,
                    depends: vec![],
                    raw_fields: BTreeMap::new(),
                },
            )]),
        };

        let current = Snapshot {
            repository,
            captured_at: Utc::now(),
            release: empty_release(),
            source_packages: BTreeMap::from([(
                "alpha".to_string(),
                SourcePackageRecord {
                    name: "alpha".to_string(),
                    version: "2.0".to_string(),
                    binaries: vec![],
                    directory: None,
                    checksums_sha256: vec![],
                    build_depends: vec![],
                    raw_fields: BTreeMap::new(),
                },
            )]),
            binary_packages: BTreeMap::from([(
                "beta-bin:arm64".to_string(),
                BinaryPackageRecord {
                    name: "beta-bin".to_string(),
                    version: "1.0".to_string(),
                    architecture: "arm64".to_string(),
                    source_name: "beta".to_string(),
                    source_version: Some("1.0".to_string()),
                    filename: None,
                    sha256: None,
                    depends: vec![],
                    raw_fields: BTreeMap::new(),
                },
            )]),
        };

        let events = diff_snapshots(Some(&previous), &current);

        assert_eq!(events.len(), 3);
        assert!(events.iter().any(|event| {
            event.kind == EventKind::SourcePackageUpdated
                && event.context.change == ChangeCause::VersionChanged
                && event.package_name == "alpha"
        }));
        assert!(events.iter().any(|event| {
            event.kind == EventKind::BinaryPackageDiscovered && event.package_name == "beta-bin"
        }));
        assert!(events.iter().any(|event| {
            event.kind == EventKind::BinaryPackageRemoved && event.package_name == "alpha-bin"
        }));
    }

    fn empty_release() -> ReleaseMetadata {
        ReleaseMetadata {
            file_name: "InRelease".to_string(),
            suite: None,
            codename: None,
            date: None,
            valid_until: None,
            architectures: vec![],
            components: vec![],
            files: vec![],
            raw_fields: BTreeMap::new(),
        }
    }
}
