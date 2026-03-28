// model.rs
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

use std::collections::BTreeMap;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RepositoryConfig {
    pub name: String,
    pub base_url: String,
    pub distribution: String,
    pub component: String,
    pub architecture: String,
}

impl RepositoryConfig {
    pub fn dists_url(&self) -> String {
        format!(
            "{}/dists/{}",
            self.base_url.trim_end_matches('/'),
            self.distribution
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Snapshot {
    pub repository: RepositoryConfig,
    pub captured_at: DateTime<Utc>,
    pub release: ReleaseMetadata,
    pub source_packages: BTreeMap<String, SourcePackageRecord>,
    pub binary_packages: BTreeMap<String, BinaryPackageRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReleaseMetadata {
    pub file_name: String,
    pub suite: Option<String>,
    pub codename: Option<String>,
    pub date: Option<String>,
    pub valid_until: Option<String>,
    pub architectures: Vec<String>,
    pub components: Vec<String>,
    pub files: Vec<ReleaseFileRecord>,
    pub raw_fields: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReleaseFileRecord {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourcePackageRecord {
    pub name: String,
    pub version: String,
    pub binaries: Vec<String>,
    pub directory: Option<String>,
    pub checksums_sha256: Vec<ChecksumFile>,
    pub build_depends: Vec<String>,
    pub raw_fields: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BinaryPackageRecord {
    pub name: String,
    pub version: String,
    pub architecture: String,
    pub source_name: String,
    pub source_version: Option<String>,
    pub filename: Option<String>,
    pub sha256: Option<String>,
    pub depends: Vec<String>,
    pub raw_fields: BTreeMap<String, String>,
}

impl BinaryPackageRecord {
    pub fn key(&self) -> String {
        binary_package_key(&self.name, &self.architecture)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChecksumFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone)]
pub struct RawMetadata {
    pub release_file_name: String,
    pub release_text: String,
    pub packages_text: String,
    pub sources_text: String,
}

#[derive(Debug, Clone)]
pub struct PersistedRawMetadata {
    pub release_file_name: String,
    pub release_path: PathBuf,
    pub packages_path: PathBuf,
    pub sources_path: PathBuf,
    pub raw_snapshot_dir: PathBuf,
}

#[derive(Debug, Clone)]
pub struct StoredSnapshot {
    pub id: i64,
    pub snapshot: Snapshot,
    pub raw_metadata: PersistedRawMetadata,
}

pub fn binary_package_key(name: &str, architecture: &str) -> String {
    format!("{name}:{architecture}")
}
