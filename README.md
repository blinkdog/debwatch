# debwatch
Watch a Debian Archive and generate an event stream

`debwatch` is a Rust CLI for observing Debian-style archives and emitting factual change events over time.

Current MVP scope:

- Fetch `InRelease` or `Release`
- Fetch and parse `Packages` and `Sources`
- Persist raw metadata snapshots on disk
- Persist normalized snapshots in SQLite
- Diff the current snapshot against the previous one
- Emit events to SQLite and JSON files

Example:

```bash
cargo run -- run \
  --base-url https://archive.ubuntu.com/ubuntu \
  --distribution noble \
  --component main \
  --architecture arm64 \
  --repo-name ubuntu-noble-main-arm64
```

Artifacts are written under `.debwatch/` by default:

- `.debwatch/debwatch.sqlite`
- `.debwatch/raw/<repo>/<timestamp>/`
- `.debwatch/events/<repo>/<timestamp>/`

## License
debwatch  
Copyright 2026 Patrick Meade.

This program is free software: you can redistribute it and/or modify
it under the terms of the GNU Affero General Public License as published
by the Free Software Foundation, either version 3 of the License, or
(at your option) any later version.

This program is distributed in the hope that it will be useful,
but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
GNU Affero General Public License for more details.

You should have received a copy of the GNU Affero General Public License
along with this program.  If not, see <https://www.gnu.org/licenses/>.
