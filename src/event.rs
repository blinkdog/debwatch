// event.rs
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

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PackageType {
    Source,
    Binary,
}

impl PackageType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Binary => "binary",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    SourcePackageDiscovered,
    SourcePackageUpdated,
    SourcePackageRemoved,
    BinaryPackageDiscovered,
    BinaryPackageUpdated,
    BinaryPackageRemoved,
}

impl EventKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::SourcePackageDiscovered => "source_package_discovered",
            Self::SourcePackageUpdated => "source_package_updated",
            Self::SourcePackageRemoved => "source_package_removed",
            Self::BinaryPackageDiscovered => "binary_package_discovered",
            Self::BinaryPackageUpdated => "binary_package_updated",
            Self::BinaryPackageRemoved => "binary_package_removed",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChangeCause {
    Added,
    Removed,
    VersionChanged,
    MetadataChanged,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EventContext {
    pub change: ChangeCause,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub architecture: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EventDraft {
    pub kind: EventKind,
    pub package_type: PackageType,
    pub package_name: String,
    pub architecture: Option<String>,
    pub old_version: Option<String>,
    pub new_version: Option<String>,
    pub context: EventContext,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EventRecord {
    pub id: String,
    pub snapshot_id: i64,
    pub occurred_at: DateTime<Utc>,
    pub repository_name: String,
    pub kind: EventKind,
    pub package_type: PackageType,
    pub package_name: String,
    pub architecture: Option<String>,
    pub old_version: Option<String>,
    pub new_version: Option<String>,
    pub context: EventContext,
}
