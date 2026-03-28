// deb822.rs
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

use anyhow::{Context, Result, bail};

pub type Paragraph = BTreeMap<String, String>;

pub fn parse_paragraphs(input: &str) -> Result<Vec<Paragraph>> {
    let mut paragraphs = Vec::new();
    let mut current = Paragraph::new();
    let mut current_key: Option<String> = None;

    for raw_line in input.lines() {
        let line = raw_line.trim_end_matches('\r');

        if line.is_empty() {
            if !current.is_empty() {
                paragraphs.push(current);
                current = Paragraph::new();
            }
            current_key = None;
            continue;
        }

        if line.starts_with(' ') || line.starts_with('\t') {
            let key = current_key
                .as_ref()
                .context("encountered continuation line before any field")?;
            let value = current
                .get_mut(key)
                .context("missing previous field for continuation line")?;
            value.push('\n');
            value.push_str(line[1..].trim_end());
            continue;
        }

        let (key, value) = line
            .split_once(':')
            .ok_or_else(|| anyhow::anyhow!("invalid deb822 line without ':' separator: {line}"))?;
        let key = key.trim().to_string();
        let value = value.trim_start().to_string();

        if key.is_empty() {
            bail!("encountered empty deb822 field name");
        }

        current_key = Some(key.clone());
        current.insert(key, value);
    }

    if !current.is_empty() {
        paragraphs.push(current);
    }

    Ok(paragraphs)
}

pub fn parse_single_paragraph(input: &str) -> Result<Paragraph> {
    let mut paragraphs = parse_paragraphs(input)?;
    paragraphs
        .drain(..)
        .next()
        .context("expected a deb822 paragraph but found no fields")
}

pub fn split_comma_separated(value: Option<&str>) -> Vec<String> {
    value
        .map(|raw| {
            raw.split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

pub fn split_whitespace_separated(value: Option<&str>) -> Vec<String> {
    value
        .map(|raw| {
            raw.split_whitespace()
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{parse_paragraphs, split_comma_separated};

    #[test]
    fn parses_multiple_paragraphs_with_continuations() {
        let input = "\
Package: alpha
Version: 1.0
Description: line one
 line two

Package: beta
Version: 2.0
";

        let paragraphs = parse_paragraphs(input).expect("deb822 should parse");

        assert_eq!(paragraphs.len(), 2);
        assert_eq!(
            paragraphs[0].get("Description").map(String::as_str),
            Some("line one\nline two")
        );
        assert_eq!(
            paragraphs[1].get("Package").map(String::as_str),
            Some("beta")
        );
    }

    #[test]
    fn splits_comma_fields() {
        let parts = split_comma_separated(Some("a, b , c"));
        assert_eq!(parts, vec!["a", "b", "c"]);
    }
}
