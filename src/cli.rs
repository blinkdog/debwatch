// cli.rs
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

use std::path::PathBuf;

use anyhow::Result;
use clap::{Args, Parser, Subcommand};

use crate::archive::ArchiveFetcher;
use crate::diff::diff_snapshots;
use crate::event::{EventDraft, EventRecord};
use crate::model::{RepositoryConfig, StoredSnapshot};
use crate::sink::default_event_sinks;
use crate::storage::{Database, persist_raw_metadata, sanitize_path_component};

#[derive(Debug, Parser)]
#[command(name = "debwatch")]
#[command(about = "Observe Debian-style archives and emit change events")]
pub struct Cli {
    #[command(subcommand)]
    command: Command,
}

impl Cli {
    pub fn run(self) -> Result<RunSummary> {
        match self.command {
            Command::Run(args) => run_once(args),
        }
    }
}

#[derive(Debug, Subcommand)]
enum Command {
    Run(RunArgs),
}

#[derive(Debug, Args)]
pub struct RunArgs {
    #[arg(long)]
    base_url: String,

    #[arg(long)]
    distribution: String,

    #[arg(long, default_value = "main")]
    component: String,

    #[arg(long, default_value = "amd64")]
    architecture: String,

    #[arg(long)]
    repo_name: Option<String>,

    #[arg(long, default_value = ".debwatch")]
    data_dir: PathBuf,

    #[arg(long)]
    database_path: Option<PathBuf>,

    #[arg(long)]
    events_dir: Option<PathBuf>,
}

#[derive(Debug)]
pub struct RunSummary {
    pub snapshot_id: i64,
    pub event_count: usize,
    pub database_path: PathBuf,
    pub raw_snapshot_dir: PathBuf,
}

fn run_once(args: RunArgs) -> Result<RunSummary> {
    let repository = RepositoryConfig {
        name: args.repo_name.unwrap_or_else(|| {
            sanitize_path_component(&format!(
                "{}-{}-{}-{}",
                args.base_url, args.distribution, args.component, args.architecture
            ))
        }),
        base_url: args.base_url,
        distribution: args.distribution,
        component: args.component,
        architecture: args.architecture,
    };

    let database_path = args
        .database_path
        .unwrap_or_else(|| args.data_dir.join("debwatch.sqlite"));
    let events_dir = args
        .events_dir
        .unwrap_or_else(|| args.data_dir.join("events"));
    let raw_root = args.data_dir.join("raw");

    let database = Database::new(&database_path);
    database.init()?;

    let previous_snapshot = database.latest_snapshot(&repository.name)?;
    let fetcher = ArchiveFetcher::new()?;
    let fetched = fetcher.fetch_snapshot(&repository)?;
    let raw_metadata = persist_raw_metadata(
        &raw_root,
        &repository.name,
        fetched.snapshot.captured_at,
        &fetched.raw_metadata,
    )?;
    let event_drafts = diff_snapshots(
        previous_snapshot.as_ref().map(|stored| &stored.snapshot),
        &fetched.snapshot,
    );
    let stored_snapshot = database.insert_snapshot(&fetched.snapshot, &raw_metadata)?;
    let events = materialize_events(&stored_snapshot, event_drafts);

    default_event_sinks(&database_path, &events_dir).emit(&stored_snapshot, &events)?;

    Ok(RunSummary {
        snapshot_id: stored_snapshot.id,
        event_count: events.len(),
        database_path,
        raw_snapshot_dir: raw_metadata.raw_snapshot_dir,
    })
}

fn materialize_events(snapshot: &StoredSnapshot, drafts: Vec<EventDraft>) -> Vec<EventRecord> {
    drafts
        .into_iter()
        .enumerate()
        .map(|(index, draft)| EventRecord {
            id: format!("{}:{:04}", snapshot.id, index + 1),
            snapshot_id: snapshot.id,
            occurred_at: snapshot.snapshot.captured_at,
            repository_name: snapshot.snapshot.repository.name.clone(),
            kind: draft.kind,
            package_type: draft.package_type,
            package_name: draft.package_name,
            architecture: draft.architecture,
            old_version: draft.old_version,
            new_version: draft.new_version,
            context: draft.context,
        })
        .collect()
}
