// storage.rs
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

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use rusqlite::{Connection, params};

use crate::event::EventRecord;
use crate::model::{PersistedRawMetadata, RawMetadata, Snapshot, StoredSnapshot};

pub struct Database {
    path: PathBuf,
}

impl Database {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn init(&self) -> Result<()> {
        let connection = self.connect()?;
        connection
            .execute_batch(
                "
                PRAGMA journal_mode = WAL;

                CREATE TABLE IF NOT EXISTS snapshots (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    repository_name TEXT NOT NULL,
                    captured_at TEXT NOT NULL,
                    release_file_name TEXT NOT NULL,
                    base_url TEXT NOT NULL,
                    distribution TEXT NOT NULL,
                    component TEXT NOT NULL,
                    architecture TEXT NOT NULL,
                    release_path TEXT NOT NULL,
                    packages_path TEXT NOT NULL,
                    sources_path TEXT NOT NULL,
                    snapshot_json TEXT NOT NULL
                );

                CREATE INDEX IF NOT EXISTS idx_snapshots_repo_captured_at
                    ON snapshots(repository_name, captured_at DESC, id DESC);

                CREATE TABLE IF NOT EXISTS events (
                    id TEXT PRIMARY KEY,
                    snapshot_id INTEGER NOT NULL,
                    occurred_at TEXT NOT NULL,
                    repository_name TEXT NOT NULL,
                    event_kind TEXT NOT NULL,
                    package_type TEXT NOT NULL,
                    package_name TEXT NOT NULL,
                    architecture TEXT,
                    old_version TEXT,
                    new_version TEXT,
                    context_json TEXT NOT NULL,
                    FOREIGN KEY(snapshot_id) REFERENCES snapshots(id)
                );

                CREATE INDEX IF NOT EXISTS idx_events_snapshot_id
                    ON events(snapshot_id);
                ",
            )
            .context("failed to initialize SQLite schema")?;
        Ok(())
    }

    pub fn latest_snapshot(&self, repository_name: &str) -> Result<Option<StoredSnapshot>> {
        let connection = self.connect()?;
        let mut statement = connection
            .prepare(
                "
                SELECT
                    id,
                    snapshot_json,
                    release_file_name,
                    release_path,
                    packages_path,
                    sources_path
                FROM snapshots
                WHERE repository_name = ?1
                ORDER BY captured_at DESC, id DESC
                LIMIT 1
                ",
            )
            .context("failed to prepare snapshot lookup")?;

        let mut rows = statement
            .query(params![repository_name])
            .context("failed to query latest snapshot")?;

        let Some(row) = rows.next().context("failed to read snapshot row")? else {
            return Ok(None);
        };

        let snapshot_json: String = row.get(1).context("missing snapshot_json column")?;
        let snapshot = serde_json::from_str::<Snapshot>(&snapshot_json)
            .context("failed to deserialize stored snapshot JSON")?;

        Ok(Some(StoredSnapshot {
            id: row.get(0).context("missing snapshot id")?,
            snapshot,
            raw_metadata: PersistedRawMetadata {
                release_file_name: row.get(2).context("missing release_file_name")?,
                release_path: PathBuf::from(
                    row.get::<_, String>(3).context("missing release_path")?,
                ),
                packages_path: PathBuf::from(
                    row.get::<_, String>(4).context("missing packages_path")?,
                ),
                sources_path: PathBuf::from(
                    row.get::<_, String>(5).context("missing sources_path")?,
                ),
                raw_snapshot_dir: row
                    .get::<_, String>(3)
                    .map(PathBuf::from)
                    .context("missing release_path for snapshot directory")?
                    .parent()
                    .context("release_path had no parent directory")?
                    .to_path_buf(),
            },
        }))
    }

    pub fn insert_snapshot(
        &self,
        snapshot: &Snapshot,
        raw_metadata: &PersistedRawMetadata,
    ) -> Result<StoredSnapshot> {
        let connection = self.connect()?;
        let snapshot_json = serde_json::to_string_pretty(snapshot)
            .context("failed to serialize snapshot to JSON")?;

        connection
            .execute(
                "
                INSERT INTO snapshots (
                    repository_name,
                    captured_at,
                    release_file_name,
                    base_url,
                    distribution,
                    component,
                    architecture,
                    release_path,
                    packages_path,
                    sources_path,
                    snapshot_json
                )
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                ",
                params![
                    snapshot.repository.name,
                    snapshot.captured_at.to_rfc3339(),
                    raw_metadata.release_file_name,
                    snapshot.repository.base_url,
                    snapshot.repository.distribution,
                    snapshot.repository.component,
                    snapshot.repository.architecture,
                    raw_metadata.release_path.to_string_lossy(),
                    raw_metadata.packages_path.to_string_lossy(),
                    raw_metadata.sources_path.to_string_lossy(),
                    snapshot_json,
                ],
            )
            .context("failed to insert snapshot")?;

        let id = connection.last_insert_rowid();

        Ok(StoredSnapshot {
            id,
            snapshot: snapshot.clone(),
            raw_metadata: raw_metadata.clone(),
        })
    }

    pub fn insert_events(&self, events: &[EventRecord]) -> Result<()> {
        if events.is_empty() {
            return Ok(());
        }

        let mut connection = self.connect()?;
        let transaction = connection
            .transaction()
            .context("failed to open event transaction")?;

        {
            let mut statement = transaction
                .prepare(
                    "
                    INSERT INTO events (
                        id,
                        snapshot_id,
                        occurred_at,
                        repository_name,
                        event_kind,
                        package_type,
                        package_name,
                        architecture,
                        old_version,
                        new_version,
                        context_json
                    )
                    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                    ",
                )
                .context("failed to prepare event insert")?;

            for event in events {
                let context_json = serde_json::to_string(&event.context)
                    .context("failed to serialize event context to JSON")?;
                statement
                    .execute(params![
                        event.id,
                        event.snapshot_id,
                        event.occurred_at.to_rfc3339(),
                        event.repository_name,
                        event.kind.as_str(),
                        event.package_type.as_str(),
                        event.package_name,
                        event.architecture,
                        event.old_version,
                        event.new_version,
                        context_json,
                    ])
                    .context("failed to insert event row")?;
            }
        }

        transaction
            .commit()
            .context("failed to commit event transaction")?;
        Ok(())
    }

    fn connect(&self) -> Result<Connection> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).with_context(|| {
                format!(
                    "failed to create database parent directory {}",
                    parent.display()
                )
            })?;
        }

        Connection::open(&self.path)
            .with_context(|| format!("failed to open SQLite database {}", self.path.display()))
    }
}

pub fn persist_raw_metadata(
    raw_root: &Path,
    repository_name: &str,
    captured_at: DateTime<Utc>,
    raw_metadata: &RawMetadata,
) -> Result<PersistedRawMetadata> {
    let snapshot_dir = raw_root
        .join(sanitize_path_component(repository_name))
        .join(captured_at.format("%Y%m%dT%H%M%SZ").to_string());

    fs::create_dir_all(&snapshot_dir).with_context(|| {
        format!(
            "failed to create raw snapshot directory {}",
            snapshot_dir.display()
        )
    })?;

    let release_path = snapshot_dir.join(&raw_metadata.release_file_name);
    let packages_path = snapshot_dir.join("Packages");
    let sources_path = snapshot_dir.join("Sources");

    fs::write(&release_path, &raw_metadata.release_text)
        .with_context(|| format!("failed to write {}", release_path.display()))?;
    fs::write(&packages_path, &raw_metadata.packages_text)
        .with_context(|| format!("failed to write {}", packages_path.display()))?;
    fs::write(&sources_path, &raw_metadata.sources_text)
        .with_context(|| format!("failed to write {}", sources_path.display()))?;

    Ok(PersistedRawMetadata {
        release_file_name: raw_metadata.release_file_name.clone(),
        release_path,
        packages_path,
        sources_path,
        raw_snapshot_dir: snapshot_dir,
    })
}

pub fn sanitize_path_component(value: &str) -> String {
    value
        .chars()
        .map(|ch| match ch {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '-' | '_' => ch,
            _ => '-',
        })
        .collect()
}
