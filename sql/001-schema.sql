-- 001-schema.sql
-- Copyright 2026 Patrick Meade.
--
-- This program is free software: you can redistribute it and/or modify
-- it under the terms of the GNU Affero General Public License as published
-- by the Free Software Foundation, either version 3 of the License, or
-- (at your option) any later version.
--
-- This program is distributed in the hope that it will be useful,
-- but WITHOUT ANY WARRANTY; without even the implied warranty of
-- MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
-- GNU Affero General Public License for more details.
--
-- You should have received a copy of the GNU Affero General Public License
-- along with this program.  If not, see <https://www.gnu.org/licenses/>.

CREATE TABLE archive_package (
    -- Row metadata
    archive_package_id   BIGSERIAL PRIMARY KEY,
    archive_package_uuid UUID NOT NULL DEFAULT uuidv7(),
    date_created         TIMESTAMPTZ NOT NULL DEFAULT now(),
    date_updated         TIMESTAMPTZ NOT NULL DEFAULT now(),
    row_version          BIGINT NOT NULL DEFAULT 0,

    -- Repository identity
    origin          TEXT NOT NULL,   -- e.g. 'Ubuntu', 'linuxmint'
    suite           TEXT NOT NULL,   -- e.g. 'noble', 'xia', 'noble-updates'
    component       TEXT NOT NULL,   -- e.g. 'main', 'universe', 'upstream'

    -- Package namespace
    package_type    TEXT NOT NULL CHECK (package_type IN ('binary', 'source')),
    package_name    TEXT NOT NULL,
    package_version TEXT NOT NULL,

    -- Binary-package-only dimension; NULL for source packages
    architecture    TEXT NULL,

    -- Useful metadata
    source_package_name     TEXT NULL,  -- for binary rows, usually the Source field or package name
    source_package_version  TEXT NULL,  -- for binary rows if Source includes explicit version
    file_name               TEXT NULL,  -- pool/... path from Packages or Sources
    file_size               BIGINT NULL,
    sha256                  TEXT NULL,

    -- Timestamps for package observations
    first_seen_at   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_seen_at    TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Enforce that source rows do not pretend to have an architecture
ALTER TABLE archive_package
ADD CONSTRAINT archive_package_architecture_ck
CHECK (
    (package_type = 'source' AND architecture IS NULL)
    OR
    (package_type = 'binary' AND architecture IS NOT NULL)
);

-- Ensure that binary packages are unique
CREATE UNIQUE INDEX archive_package_binary_uniq
ON archive_package (
    origin,
    suite,
    component,
    package_name,
    package_version,
    architecture
)
WHERE package_type = 'binary';

-- Ensure that source packages are unique
CREATE UNIQUE INDEX archive_package_source_uniq
ON archive_package (
    origin,
    suite,
    component,
    package_name,
    package_version
)
WHERE package_type = 'source';
