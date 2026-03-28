// sink.rs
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

use crate::event::EventRecord;
use crate::model::StoredSnapshot;
use crate::storage::{Database, sanitize_path_component};

pub trait EventSink {
    fn emit(&self, snapshot: &StoredSnapshot, events: &[EventRecord]) -> Result<()>;
}

pub struct SqliteEventSink {
    database_path: PathBuf,
}

impl SqliteEventSink {
    pub fn new(database_path: impl Into<PathBuf>) -> Self {
        Self {
            database_path: database_path.into(),
        }
    }
}

impl EventSink for SqliteEventSink {
    fn emit(&self, _snapshot: &StoredSnapshot, events: &[EventRecord]) -> Result<()> {
        let database = Database::new(&self.database_path);
        database.insert_events(events)
    }
}

pub struct JsonFileEventSink {
    output_root: PathBuf,
}

impl JsonFileEventSink {
    pub fn new(output_root: impl Into<PathBuf>) -> Self {
        Self {
            output_root: output_root.into(),
        }
    }
}

impl EventSink for JsonFileEventSink {
    fn emit(&self, snapshot: &StoredSnapshot, events: &[EventRecord]) -> Result<()> {
        if events.is_empty() {
            return Ok(());
        }

        let repo_dir = self
            .output_root
            .join(sanitize_path_component(&snapshot.snapshot.repository.name));
        let run_dir = repo_dir.join(
            snapshot
                .snapshot
                .captured_at
                .format("%Y%m%dT%H%M%SZ")
                .to_string(),
        );
        fs::create_dir_all(&run_dir)
            .with_context(|| format!("failed to create event directory {}", run_dir.display()))?;

        for (index, event) in events.iter().enumerate() {
            let file_name = format!("{:04}_{}.json", index + 1, event.id.replace(':', "_"));
            let file_path = run_dir.join(file_name);
            let json = serde_json::to_string_pretty(event)
                .context("failed to serialize event record to JSON")?;
            fs::write(&file_path, json)
                .with_context(|| format!("failed to write event file {}", file_path.display()))?;
        }

        Ok(())
    }
}

pub struct FanoutEventSink {
    sinks: Vec<Box<dyn EventSink>>,
}

impl FanoutEventSink {
    pub fn new(sinks: Vec<Box<dyn EventSink>>) -> Self {
        Self { sinks }
    }

    pub fn emit(&self, snapshot: &StoredSnapshot, events: &[EventRecord]) -> Result<()> {
        for sink in &self.sinks {
            sink.emit(snapshot, events)?;
        }
        Ok(())
    }
}

pub fn default_event_sinks(database_path: &Path, events_dir: &Path) -> FanoutEventSink {
    FanoutEventSink::new(vec![
        Box::new(SqliteEventSink::new(database_path)),
        Box::new(JsonFileEventSink::new(events_dir)),
    ])
}
