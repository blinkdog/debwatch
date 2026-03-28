// archive.rs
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
use std::io::Read;

use anyhow::{Context, Result, bail};
use chrono::Utc;
use flate2::read::GzDecoder;
use reqwest::StatusCode;
use reqwest::blocking::{Client, Response};
use xz2::read::XzDecoder;

use crate::deb822::{
    Paragraph, parse_paragraphs, parse_single_paragraph, split_comma_separated,
    split_whitespace_separated,
};
use crate::model::{
    BinaryPackageRecord, ChecksumFile, RawMetadata, ReleaseFileRecord, ReleaseMetadata,
    RepositoryConfig, Snapshot, SourcePackageRecord,
};

pub struct ArchiveFetcher {
    client: Client,
}

impl ArchiveFetcher {
    pub fn new() -> Result<Self> {
        let client = Client::builder()
            .user_agent(format!("debwatch/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .context("failed to construct HTTP client")?;
        Ok(Self { client })
    }

    pub fn fetch_snapshot(&self, repository: &RepositoryConfig) -> Result<RawSnapshot> {
        let (release_file_name, release_text) = self.fetch_release(repository)?;
        let release_paragraph = parse_single_paragraph(&release_text)
            .context("failed to parse release metadata as deb822")?;
        let release = release_from_paragraph(release_file_name.clone(), &release_paragraph)?;

        let packages_index = select_index_path(
            &release,
            &format!(
                "{}/binary-{}/Packages",
                repository.component, repository.architecture
            ),
        );
        let sources_index = select_index_path(
            &release,
            &format!("{}/source/Sources", repository.component),
        );

        let packages_text = self.fetch_index(repository, &packages_index)?;
        let sources_text = self.fetch_index(repository, &sources_index)?;

        let source_packages = parse_source_packages(&sources_text)?;
        let binary_packages = parse_binary_packages(&packages_text)?;

        let snapshot = Snapshot {
            repository: repository.clone(),
            captured_at: Utc::now(),
            release,
            source_packages,
            binary_packages,
        };

        Ok(RawSnapshot {
            snapshot,
            raw_metadata: RawMetadata {
                release_file_name,
                release_text,
                packages_text,
                sources_text,
            },
        })
    }

    fn fetch_release(&self, repository: &RepositoryConfig) -> Result<(String, String)> {
        let candidates = ["InRelease", "Release"];
        let base = repository.dists_url();

        for candidate in candidates {
            let url = format!("{base}/{candidate}");
            match self.get_bytes(&url) {
                Ok(bytes) => {
                    let text = String::from_utf8(bytes)
                        .with_context(|| format!("release file {url} was not valid UTF-8"))?;
                    let text = if candidate == "InRelease" {
                        extract_clearsigned_body(&text)?
                    } else {
                        text
                    };
                    return Ok((candidate.to_string(), text));
                }
                Err(FetchError::NotFound) => continue,
                Err(FetchError::Request(err)) => {
                    return Err(err)
                        .with_context(|| format!("failed to fetch release metadata from {url}"));
                }
            }
        }

        bail!(
            "repository {} did not expose dists/{}/InRelease or Release",
            repository.base_url,
            repository.distribution
        );
    }

    fn fetch_index(&self, repository: &RepositoryConfig, relative_path: &str) -> Result<String> {
        let candidates = index_candidates(relative_path);
        let base = repository.dists_url();

        for candidate in candidates {
            let url = format!("{base}/{candidate}");
            match self.get_bytes(&url) {
                Ok(bytes) => return decode_index(&candidate, bytes),
                Err(FetchError::NotFound) => continue,
                Err(FetchError::Request(err)) => {
                    return Err(err)
                        .with_context(|| format!("failed to fetch archive index from {url}"));
                }
            }
        }

        bail!(
            "could not find archive index {} (.xz, .gz, or plain) for repository {}",
            relative_path,
            repository.name
        );
    }

    fn get_bytes(&self, url: &str) -> std::result::Result<Vec<u8>, FetchError> {
        let response = self
            .client
            .get(url)
            .send()
            .map_err(|err| FetchError::Request(err.into()))?;

        match response.status() {
            StatusCode::NOT_FOUND | StatusCode::GONE => Err(FetchError::NotFound),
            status if !status.is_success() => Err(FetchError::Request(anyhow::anyhow!(
                "unexpected HTTP status {status} while fetching {url}"
            ))),
            _ => read_response_bytes(response).map_err(FetchError::Request),
        }
    }
}

pub struct RawSnapshot {
    pub snapshot: Snapshot,
    pub raw_metadata: RawMetadata,
}

enum FetchError {
    NotFound,
    Request(anyhow::Error),
}

fn read_response_bytes(mut response: Response) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    response
        .copy_to(&mut bytes)
        .context("failed to read HTTP response body")?;
    Ok(bytes)
}

fn extract_clearsigned_body(input: &str) -> Result<String> {
    if !input.starts_with("-----BEGIN PGP SIGNED MESSAGE-----") {
        return Ok(input.to_string());
    }

    let body_start = input
        .find("\n\n")
        .context("malformed InRelease: missing blank line after armored headers")?
        + 2;
    let signature_start = input
        .find("\n-----BEGIN PGP SIGNATURE-----")
        .context("malformed InRelease: missing PGP signature block")?;

    let mut body = String::new();
    for line in input[body_start..signature_start].lines() {
        if let Some(unescaped) = line.strip_prefix("- ") {
            body.push_str(unescaped);
        } else {
            body.push_str(line);
        }
        body.push('\n');
    }

    Ok(body)
}

fn release_from_paragraph(file_name: String, paragraph: &Paragraph) -> Result<ReleaseMetadata> {
    let files = parse_release_files(paragraph)?;

    Ok(ReleaseMetadata {
        file_name,
        suite: paragraph.get("Suite").cloned(),
        codename: paragraph.get("Codename").cloned(),
        date: paragraph.get("Date").cloned(),
        valid_until: paragraph.get("Valid-Until").cloned(),
        architectures: split_whitespace_separated(
            paragraph.get("Architectures").map(String::as_str),
        ),
        components: split_whitespace_separated(paragraph.get("Components").map(String::as_str)),
        files,
        raw_fields: paragraph.clone(),
    })
}

fn parse_release_files(paragraph: &Paragraph) -> Result<Vec<ReleaseFileRecord>> {
    let Some(raw_sha256) = paragraph.get("SHA256") else {
        return Ok(Vec::new());
    };

    let mut files = Vec::new();
    for line in raw_sha256
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        let mut parts = line.split_whitespace();
        let sha256 = parts
            .next()
            .context("missing SHA256 digest in Release field")?;
        let size = parts
            .next()
            .context("missing file size in Release field")?
            .parse::<u64>()
            .with_context(|| format!("invalid file size in Release field: {line}"))?;
        let path = parts.collect::<Vec<_>>().join(" ");

        if path.is_empty() {
            bail!("missing file path in Release SHA256 entry: {line}");
        }

        files.push(ReleaseFileRecord {
            path,
            size,
            sha256: sha256.to_string(),
        });
    }

    Ok(files)
}

fn select_index_path(release: &ReleaseMetadata, preferred: &str) -> String {
    if release.files.iter().any(|entry| entry.path == preferred) {
        return preferred.to_string();
    }

    for suffix in [".xz", ".gz"] {
        let candidate = format!("{preferred}{suffix}");
        if release.files.iter().any(|entry| entry.path == candidate) {
            return candidate;
        }
    }

    preferred.to_string()
}

fn index_candidates(relative_path: &str) -> Vec<String> {
    if relative_path.ends_with(".xz") || relative_path.ends_with(".gz") {
        vec![relative_path.to_string()]
    } else {
        vec![
            relative_path.to_string(),
            format!("{relative_path}.xz"),
            format!("{relative_path}.gz"),
        ]
    }
}

fn decode_index(path: &str, bytes: Vec<u8>) -> Result<String> {
    if path.ends_with(".xz") {
        let mut decoder = XzDecoder::new(bytes.as_slice());
        let mut text = String::new();
        decoder
            .read_to_string(&mut text)
            .with_context(|| format!("failed to decompress xz index {path}"))?;
        return Ok(text);
    }

    if path.ends_with(".gz") {
        let mut decoder = GzDecoder::new(bytes.as_slice());
        let mut text = String::new();
        decoder
            .read_to_string(&mut text)
            .with_context(|| format!("failed to decompress gzip index {path}"))?;
        return Ok(text);
    }

    String::from_utf8(bytes).with_context(|| format!("index {path} was not valid UTF-8"))
}

fn parse_source_packages(input: &str) -> Result<BTreeMap<String, SourcePackageRecord>> {
    let paragraphs = parse_paragraphs(input).context("failed to parse Sources file as deb822")?;
    let mut packages = BTreeMap::new();

    for paragraph in paragraphs {
        let package = parse_source_package(paragraph)?;
        packages.insert(package.name.clone(), package);
    }

    Ok(packages)
}

fn parse_source_package(paragraph: Paragraph) -> Result<SourcePackageRecord> {
    let name = paragraph
        .get("Package")
        .cloned()
        .context("source paragraph missing Package field")?;
    let version = paragraph
        .get("Version")
        .cloned()
        .context("source paragraph missing Version field")?;

    Ok(SourcePackageRecord {
        name,
        version,
        binaries: split_comma_separated(paragraph.get("Binary").map(String::as_str)),
        directory: paragraph.get("Directory").cloned(),
        checksums_sha256: parse_checksums(paragraph.get("Checksums-Sha256").map(String::as_str))?,
        build_depends: split_comma_separated(paragraph.get("Build-Depends").map(String::as_str)),
        raw_fields: paragraph,
    })
}

fn parse_binary_packages(input: &str) -> Result<BTreeMap<String, BinaryPackageRecord>> {
    let paragraphs = parse_paragraphs(input).context("failed to parse Packages file as deb822")?;
    let mut packages = BTreeMap::new();

    for paragraph in paragraphs {
        let package = parse_binary_package(paragraph)?;
        packages.insert(package.key(), package);
    }

    Ok(packages)
}

fn parse_binary_package(paragraph: Paragraph) -> Result<BinaryPackageRecord> {
    let name = paragraph
        .get("Package")
        .cloned()
        .context("binary paragraph missing Package field")?;
    let version = paragraph
        .get("Version")
        .cloned()
        .context("binary paragraph missing Version field")?;
    let architecture = paragraph
        .get("Architecture")
        .cloned()
        .context("binary paragraph missing Architecture field")?;
    let (source_name, source_version) =
        parse_source_reference(paragraph.get("Source").map(String::as_str), &name, &version);

    Ok(BinaryPackageRecord {
        name,
        version,
        architecture,
        source_name,
        source_version,
        filename: paragraph.get("Filename").cloned(),
        sha256: paragraph.get("SHA256").cloned(),
        depends: split_comma_separated(paragraph.get("Depends").map(String::as_str)),
        raw_fields: paragraph,
    })
}

fn parse_source_reference(
    source: Option<&str>,
    package_name: &str,
    package_version: &str,
) -> (String, Option<String>) {
    match source {
        Some(raw) => {
            if let Some((name, version)) = raw.split_once('(') {
                let version = version.trim().trim_end_matches(')').trim().to_string();
                (name.trim().to_string(), Some(version))
            } else {
                (raw.trim().to_string(), Some(package_version.to_string()))
            }
        }
        None => (package_name.to_string(), Some(package_version.to_string())),
    }
}

fn parse_checksums(value: Option<&str>) -> Result<Vec<ChecksumFile>> {
    let Some(raw) = value else {
        return Ok(Vec::new());
    };

    let mut files = Vec::new();
    for line in raw.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let mut parts = line.split_whitespace();
        let sha256 = parts
            .next()
            .context("missing checksum digest in Checksums-Sha256")?;
        let size = parts
            .next()
            .context("missing checksum file size in Checksums-Sha256")?
            .parse::<u64>()
            .with_context(|| format!("invalid checksum file size in line: {line}"))?;
        let path = parts.collect::<Vec<_>>().join(" ");

        if path.is_empty() {
            bail!("missing checksum file path in line: {line}");
        }

        files.push(ChecksumFile {
            path,
            size,
            sha256: sha256.to_string(),
        });
    }

    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::{extract_clearsigned_body, parse_source_reference};

    #[test]
    fn strips_inrelease_armor() {
        let input = "\
-----BEGIN PGP SIGNED MESSAGE-----
Hash: SHA256

Suite: stable
Codename: xia
-----BEGIN PGP SIGNATURE-----
sig
-----END PGP SIGNATURE-----
";

        let body = extract_clearsigned_body(input).expect("inrelease should parse");

        assert!(body.contains("Suite: stable"));
        assert!(!body.contains("PGP SIGNATURE"));
    }

    #[test]
    fn parses_binary_source_reference() {
        let (name, version) = parse_source_reference(Some("alpha (2.0)"), "alpha-bin", "1.0");
        assert_eq!(name, "alpha");
        assert_eq!(version.as_deref(), Some("2.0"));
    }
}
