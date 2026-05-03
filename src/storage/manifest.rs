use std::path::Path;
use std::str::FromStr;

use rusqlite::{params, Connection};

use crate::error::{KeplrError, Result};
use crate::models::{ChunkMetadata, EncodingScheme, FileEntry, FileStatus, Fragment};

pub struct Manifest {
    conn: Connection,
}

impl Manifest {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path).map_err(|err| KeplrError::Storage(err.to_string()))?;
        let manifest = Self { conn };
        manifest.init_schema()?;
        Ok(manifest)
    }

    fn init_schema(&self) -> Result<()> {
        self.conn
            .execute_batch(
                "
                CREATE TABLE IF NOT EXISTS files (
                    id TEXT PRIMARY KEY,
                    original_name TEXT NOT NULL,
                    file_size INTEGER NOT NULL,
                    file_hash TEXT NOT NULL,
                    threshold INTEGER NOT NULL,
                    total_shards INTEGER NOT NULL,
                    kdf_salt TEXT NOT NULL,
                    created_at TEXT NOT NULL,
                    status TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS fragments (
                    id TEXT PRIMARY KEY,
                    file_id TEXT NOT NULL,
                    chunk_index INTEGER NOT NULL DEFAULT 0,
                    fragment_index INTEGER NOT NULL,
                    provider TEXT NOT NULL,
                    provider_file_id TEXT NOT NULL,
                    fragment_size INTEGER NOT NULL,
                    fragment_hash TEXT NOT NULL,
                    FOREIGN KEY(file_id) REFERENCES files(id)
                );

                CREATE INDEX IF NOT EXISTS idx_fragments_file_id ON fragments(file_id);

                CREATE TABLE IF NOT EXISTS chunk_metadata (
                    file_id TEXT NOT NULL,
                    chunk_index INTEGER NOT NULL,
                    encoding_scheme TEXT NOT NULL,
                    threshold INTEGER NOT NULL,
                    total_shards INTEGER NOT NULL,
                    shard_size INTEGER NOT NULL,
                    encrypted_len INTEGER NOT NULL,
                    PRIMARY KEY(file_id, chunk_index),
                    FOREIGN KEY(file_id) REFERENCES files(id)
                );
                ",
            )
            .map_err(|err| KeplrError::Storage(err.to_string()))?;

        let has_chunk_index = {
            let mut stmt = self
                .conn
                .prepare("PRAGMA table_info(fragments)")
                .map_err(|err| KeplrError::Storage(err.to_string()))?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(1))
                .map_err(|err| KeplrError::Storage(err.to_string()))?;

            rows.collect::<std::result::Result<Vec<_>, _>>()
                .map_err(|err| KeplrError::Storage(err.to_string()))?
                .into_iter()
                .any(|name| name == "chunk_index")
        };

        if !has_chunk_index {
            self.conn
                .execute(
                    "ALTER TABLE fragments ADD COLUMN chunk_index INTEGER NOT NULL DEFAULT 0",
                    [],
                )
                .map_err(|err| KeplrError::Storage(err.to_string()))?;
        }

        Ok(())
    }

    pub fn add_file(&self, file: &FileEntry) -> Result<()> {
        self.conn
            .execute(
                "
                INSERT INTO files (
                    id, original_name, file_size, file_hash, threshold, total_shards,
                    kdf_salt, created_at, status
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                ",
                params![
                    file.id,
                    file.original_name,
                    file.file_size,
                    file.file_hash,
                    file.threshold,
                    file.total_shards,
                    file.kdf_salt,
                    file.created_at.to_rfc3339(),
                    file.status.as_str(),
                ],
            )
            .map_err(|err| KeplrError::Storage(err.to_string()))?;
        Ok(())
    }

    pub fn add_fragment(&self, fragment: &Fragment) -> Result<()> {
        self.conn
            .execute(
                "
                INSERT INTO fragments (
                    id, file_id, chunk_index, fragment_index, provider, provider_file_id,
                    fragment_size, fragment_hash
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                ",
                params![
                    fragment.id,
                    fragment.file_id,
                    fragment.chunk_index,
                    fragment.fragment_index,
                    fragment.provider,
                    fragment.provider_file_id,
                    fragment.fragment_size,
                    fragment.fragment_hash,
                ],
            )
            .map_err(|err| KeplrError::Storage(err.to_string()))?;
        Ok(())
    }

    pub fn add_chunk_metadata(&self, metadata: &ChunkMetadata) -> Result<()> {
        self.conn
            .execute(
                "
                INSERT INTO chunk_metadata (
                    file_id, chunk_index, encoding_scheme, threshold, total_shards,
                    shard_size, encrypted_len
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                ",
                params![
                    metadata.file_id,
                    metadata.chunk_index,
                    metadata.encoding_scheme.as_str(),
                    metadata.threshold,
                    metadata.total_shards,
                    metadata.shard_size,
                    metadata.encrypted_len,
                ],
            )
            .map_err(|err| KeplrError::Storage(err.to_string()))?;
        Ok(())
    }

    pub fn add_chunk_with_fragments(
        &mut self,
        metadata: &ChunkMetadata,
        fragments: &[Fragment],
    ) -> Result<()> {
        let tx = self
            .conn
            .transaction()
            .map_err(|err| KeplrError::Storage(err.to_string()))?;
        tx.execute(
            "
            INSERT INTO chunk_metadata (
                file_id, chunk_index, encoding_scheme, threshold, total_shards,
                shard_size, encrypted_len
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
            ",
            params![
                metadata.file_id,
                metadata.chunk_index,
                metadata.encoding_scheme.as_str(),
                metadata.threshold,
                metadata.total_shards,
                metadata.shard_size,
                metadata.encrypted_len,
            ],
        )
        .map_err(|err| KeplrError::Storage(err.to_string()))?;

        for fragment in fragments {
            tx.execute(
                "
                INSERT INTO fragments (
                    id, file_id, chunk_index, fragment_index, provider, provider_file_id,
                    fragment_size, fragment_hash
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                ",
                params![
                    fragment.id,
                    fragment.file_id,
                    fragment.chunk_index,
                    fragment.fragment_index,
                    fragment.provider,
                    fragment.provider_file_id,
                    fragment.fragment_size,
                    fragment.fragment_hash,
                ],
            )
            .map_err(|err| KeplrError::Storage(err.to_string()))?;
        }

        tx.commit()
            .map_err(|err| KeplrError::Storage(err.to_string()))?;
        Ok(())
    }

    pub fn update_file_status(&self, file_id: &str, status: FileStatus) -> Result<()> {
        let updated = self
            .conn
            .execute(
                "
                UPDATE files
                SET status = ?1
                WHERE id = ?2
                ",
                params![status.as_str(), file_id],
            )
            .map_err(|err| KeplrError::Storage(err.to_string()))?;

        if updated == 0 {
            return Err(KeplrError::NotFound(file_id.to_string()));
        }

        Ok(())
    }

    pub fn get_file(&self, id: &str) -> Result<FileEntry> {
        let mut stmt = self
            .conn
            .prepare(
                "
                SELECT id, original_name, file_size, file_hash, threshold, total_shards,
                       kdf_salt, created_at, status
                FROM files
                WHERE id = ?1
                ",
            )
            .map_err(|err| KeplrError::Storage(err.to_string()))?;

        stmt.query_row(params![id], |row| {
            let created_at: String = row.get(7)?;
            let status: String = row.get(8)?;
            Ok(FileEntry {
                id: row.get(0)?,
                original_name: row.get(1)?,
                file_size: row.get(2)?,
                file_hash: row.get(3)?,
                threshold: row.get(4)?,
                total_shards: row.get(5)?,
                kdf_salt: row.get(6)?,
                created_at: chrono::DateTime::parse_from_rfc3339(&created_at)
                    .map_err(|err| {
                        rusqlite::Error::FromSqlConversionFailure(
                            7,
                            rusqlite::types::Type::Text,
                            Box::new(err),
                        )
                    })?
                    .with_timezone(&chrono::Utc),
                status: FileStatus::from_str(&status).map_err(|err| {
                    rusqlite::Error::FromSqlConversionFailure(
                        8,
                        rusqlite::types::Type::Text,
                        Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, err)),
                    )
                })?,
            })
        })
        .map_err(|err| match err {
            rusqlite::Error::QueryReturnedNoRows => KeplrError::NotFound(id.to_string()),
            _ => KeplrError::Storage(err.to_string()),
        })
    }

    pub fn resolve_file_id(&self, query: &str) -> Result<String> {
        let mut stmt = self
            .conn
            .prepare(
                "
                SELECT id
                FROM files
                WHERE status = 'active' AND id LIKE ?1
                ORDER BY created_at DESC
                ",
            )
            .map_err(|err| KeplrError::Storage(err.to_string()))?;

        let rows = stmt
            .query_map(params![format!("{query}%")], |row| row.get::<_, String>(0))
            .map_err(|err| KeplrError::Storage(err.to_string()))?;

        let matches = rows
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|err| KeplrError::Storage(err.to_string()))?;

        match matches.len() {
            0 => Err(KeplrError::NotFound(query.to_string())),
            1 => Ok(matches[0].clone()),
            _ => Err(KeplrError::Config(format!(
                "file id prefix is ambiguous: {query}"
            ))),
        }
    }

    pub fn get_fragments(&self, file_id: &str) -> Result<Vec<Fragment>> {
        let mut stmt = self
            .conn
            .prepare(
                "
                SELECT id, file_id, chunk_index, fragment_index, provider, provider_file_id,
                       fragment_size, fragment_hash
                FROM fragments
                WHERE file_id = ?1
                ORDER BY chunk_index ASC, fragment_index ASC
                ",
            )
            .map_err(|err| KeplrError::Storage(err.to_string()))?;

        let rows = stmt
            .query_map(params![file_id], |row| {
                Ok(Fragment {
                    id: row.get(0)?,
                    file_id: row.get(1)?,
                    chunk_index: row.get(2)?,
                    fragment_index: row.get(3)?,
                    provider: row.get(4)?,
                    provider_file_id: row.get(5)?,
                    fragment_size: row.get(6)?,
                    fragment_hash: row.get(7)?,
                })
            })
            .map_err(|err| KeplrError::Storage(err.to_string()))?;

        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|err| KeplrError::Storage(err.to_string()))
    }

    pub fn get_chunk_metadata(&self, file_id: &str) -> Result<Vec<ChunkMetadata>> {
        let mut stmt = self
            .conn
            .prepare(
                "
                SELECT file_id, chunk_index, encoding_scheme, threshold, total_shards,
                       shard_size, encrypted_len
                FROM chunk_metadata
                WHERE file_id = ?1
                ORDER BY chunk_index ASC
                ",
            )
            .map_err(|err| KeplrError::Storage(err.to_string()))?;

        let rows = stmt
            .query_map(params![file_id], |row| {
                let encoding_scheme: String = row.get(2)?;
                Ok(ChunkMetadata {
                    file_id: row.get(0)?,
                    chunk_index: row.get(1)?,
                    encoding_scheme: EncodingScheme::from_str(&encoding_scheme).map_err(|err| {
                        rusqlite::Error::FromSqlConversionFailure(
                            2,
                            rusqlite::types::Type::Text,
                            Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, err)),
                        )
                    })?,
                    threshold: row.get(3)?,
                    total_shards: row.get(4)?,
                    shard_size: row.get(5)?,
                    encrypted_len: row.get(6)?,
                })
            })
            .map_err(|err| KeplrError::Storage(err.to_string()))?;

        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|err| KeplrError::Storage(err.to_string()))
    }

    pub fn expected_fragments_for_file(&self, file: &FileEntry) -> Result<usize> {
        let metadata = self.get_chunk_metadata(&file.id)?;
        if !metadata.is_empty() {
            return Ok(metadata
                .iter()
                .map(|chunk| chunk.total_shards as usize)
                .sum());
        }

        let chunk_count = self
            .get_fragments(&file.id)?
            .iter()
            .map(|fragment| fragment.chunk_index)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            .max(1);
        Ok(chunk_count * file.total_shards as usize)
    }

    pub fn required_fragments_for_file(&self, file: &FileEntry) -> Result<usize> {
        let metadata = self.get_chunk_metadata(&file.id)?;
        if !metadata.is_empty() {
            return Ok(metadata.iter().map(|chunk| chunk.threshold as usize).sum());
        }

        let chunk_count = self
            .get_fragments(&file.id)?
            .iter()
            .map(|fragment| fragment.chunk_index)
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            .max(1);
        Ok(chunk_count * file.threshold as usize)
    }

    pub fn find_active_file_by_hash(&self, file_hash: &str) -> Result<Option<FileEntry>> {
        let mut stmt = self
            .conn
            .prepare(
                "
                SELECT id, original_name, file_size, file_hash, threshold, total_shards,
                       kdf_salt, created_at, status
                FROM files
                WHERE status = 'active' AND file_hash = ?1
                ORDER BY created_at DESC
                LIMIT 1
                ",
            )
            .map_err(|err| KeplrError::Storage(err.to_string()))?;

        match stmt.query_row(params![file_hash], |row| {
            let created_at: String = row.get(7)?;
            let status: String = row.get(8)?;
            Ok(FileEntry {
                id: row.get(0)?,
                original_name: row.get(1)?,
                file_size: row.get(2)?,
                file_hash: row.get(3)?,
                threshold: row.get(4)?,
                total_shards: row.get(5)?,
                kdf_salt: row.get(6)?,
                created_at: chrono::DateTime::parse_from_rfc3339(&created_at)
                    .map_err(|err| {
                        rusqlite::Error::FromSqlConversionFailure(
                            7,
                            rusqlite::types::Type::Text,
                            Box::new(err),
                        )
                    })?
                    .with_timezone(&chrono::Utc),
                status: FileStatus::from_str(&status).map_err(|err| {
                    rusqlite::Error::FromSqlConversionFailure(
                        8,
                        rusqlite::types::Type::Text,
                        Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, err)),
                    )
                })?,
            })
        }) {
            Ok(file) => Ok(Some(file)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(err) => Err(KeplrError::Storage(err.to_string())),
        }
    }

    pub fn find_active_file_by_name_and_size(
        &self,
        name: &str,
        size: u64,
    ) -> Result<Option<FileEntry>> {
        let mut stmt = self
            .conn
            .prepare(
                "
                SELECT id, original_name, file_size, file_hash, threshold, total_shards,
                       kdf_salt, created_at, status
                FROM files
                WHERE status = 'active' AND original_name = ?1 AND file_size = ?2
                ORDER BY created_at DESC
                LIMIT 1
                ",
            )
            .map_err(|err| KeplrError::Storage(err.to_string()))?;

        match stmt.query_row(params![name, size as i64], |row| {
            let created_at: String = row.get(7)?;
            let status: String = row.get(8)?;
            Ok(FileEntry {
                id: row.get(0)?,
                original_name: row.get(1)?,
                file_size: row.get(2)?,
                file_hash: row.get(3)?,
                threshold: row.get(4)?,
                total_shards: row.get(5)?,
                kdf_salt: row.get(6)?,
                created_at: chrono::DateTime::parse_from_rfc3339(&created_at)
                    .map_err(|err| {
                        rusqlite::Error::FromSqlConversionFailure(
                            7,
                            rusqlite::types::Type::Text,
                            Box::new(err),
                        )
                    })?
                    .with_timezone(&chrono::Utc),
                status: FileStatus::from_str(&status).map_err(|err| {
                    rusqlite::Error::FromSqlConversionFailure(
                        8,
                        rusqlite::types::Type::Text,
                        Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, err)),
                    )
                })?,
            })
        }) {
            Ok(file) => Ok(Some(file)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(err) => Err(KeplrError::Storage(err.to_string())),
        }
    }

    pub fn get_uploading_files(&self) -> Result<Vec<FileEntry>> {
        let mut stmt = self
            .conn
            .prepare(
                "
                SELECT id, original_name, file_size, file_hash, threshold, total_shards,
                       kdf_salt, created_at, status
                FROM files
                WHERE status = 'uploading'
                ORDER BY created_at DESC
                ",
            )
            .map_err(|err| KeplrError::Storage(err.to_string()))?;

        let rows = stmt
            .query_map([], |row| {
                let created_at: String = row.get(7)?;
                let status: String = row.get(8)?;
                Ok(FileEntry {
                    id: row.get(0)?,
                    original_name: row.get(1)?,
                    file_size: row.get(2)?,
                    file_hash: row.get(3)?,
                    threshold: row.get(4)?,
                    total_shards: row.get(5)?,
                    kdf_salt: row.get(6)?,
                    created_at: chrono::DateTime::parse_from_rfc3339(&created_at)
                        .map_err(|err| {
                            rusqlite::Error::FromSqlConversionFailure(
                                7,
                                rusqlite::types::Type::Text,
                                Box::new(err),
                            )
                        })?
                        .with_timezone(&chrono::Utc),
                    status: FileStatus::from_str(&status).map_err(|err| {
                        rusqlite::Error::FromSqlConversionFailure(
                            8,
                            rusqlite::types::Type::Text,
                            Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, err)),
                        )
                    })?,
                })
            })
            .map_err(|err| KeplrError::Storage(err.to_string()))?;

        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|err| KeplrError::Storage(err.to_string()))
    }

    pub fn delete_fragment(&self, fragment_id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM fragments WHERE id = ?1", params![fragment_id])
            .map_err(|err| KeplrError::Storage(err.to_string()))?;
        Ok(())
    }

    pub fn delete_file(&self, file_id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM files WHERE id = ?1", params![file_id])
            .map_err(|err| KeplrError::Storage(err.to_string()))?;
        Ok(())
    }

    pub fn delete_file_metadata(&self, file_id: &str) -> Result<()> {
        self.conn
            .execute(
                "DELETE FROM chunk_metadata WHERE file_id = ?1",
                params![file_id],
            )
            .map_err(|err| KeplrError::Storage(err.to_string()))?;
        self.conn
            .execute(
                "DELETE FROM fragments WHERE file_id = ?1",
                params![file_id],
            )
            .map_err(|err| KeplrError::Storage(err.to_string()))?;
        self.conn
            .execute("DELETE FROM files WHERE id = ?1", params![file_id])
            .map_err(|err| KeplrError::Storage(err.to_string()))?;
        Ok(())
    }

    pub fn list_files(&self) -> Result<Vec<FileEntry>> {
        let mut stmt = self
            .conn
            .prepare(
                "
                SELECT id, original_name, file_size, file_hash, threshold, total_shards,
                       kdf_salt, created_at, status
                FROM files
                WHERE status = 'active'
                ORDER BY created_at DESC
                ",
            )
            .map_err(|err| KeplrError::Storage(err.to_string()))?;

        let rows = stmt
            .query_map([], |row| {
                let created_at: String = row.get(7)?;
                let status: String = row.get(8)?;
                Ok(FileEntry {
                    id: row.get(0)?,
                    original_name: row.get(1)?,
                    file_size: row.get(2)?,
                    file_hash: row.get(3)?,
                    threshold: row.get(4)?,
                    total_shards: row.get(5)?,
                    kdf_salt: row.get(6)?,
                    created_at: chrono::DateTime::parse_from_rfc3339(&created_at)
                        .map_err(|err| {
                            rusqlite::Error::FromSqlConversionFailure(
                                7,
                                rusqlite::types::Type::Text,
                                Box::new(err),
                            )
                        })?
                        .with_timezone(&chrono::Utc),
                    status: FileStatus::from_str(&status).map_err(|err| {
                        rusqlite::Error::FromSqlConversionFailure(
                            8,
                            rusqlite::types::Type::Text,
                            Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, err)),
                        )
                    })?,
                })
            })
            .map_err(|err| KeplrError::Storage(err.to_string()))?;

        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|err| KeplrError::Storage(err.to_string()))
    }

    pub fn count_fragments_for_provider(&self, provider: &str) -> Result<u64> {
        let mut stmt = self
            .conn
            .prepare("SELECT COUNT(*) FROM fragments WHERE provider = ?1")
            .map_err(|err| KeplrError::Storage(err.to_string()))?;

        stmt.query_row(params![provider], |row| row.get(0))
            .map_err(|err| KeplrError::Storage(err.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::Manifest;
    use crate::error::KeplrError;
    use crate::models::{ChunkMetadata, EncodingScheme, FileEntry, FileStatus, Fragment};

    fn sample_file(status: FileStatus) -> FileEntry {
        FileEntry::new(
            "archive.tar".to_string(),
            1024,
            "hash".to_string(),
            2,
            3,
            "salt".to_string(),
            status,
        )
    }

    fn sample_fragment(file_id: String, index: u8, provider: &str) -> Fragment {
        Fragment {
            id: format!("fragment-{index}"),
            file_id,
            chunk_index: 0,
            fragment_index: index,
            provider: provider.to_string(),
            provider_file_id: format!("remote-{index}"),
            fragment_size: 512,
            fragment_hash: format!("hash-{index}"),
        }
    }

    #[test]
    fn count_fragments_for_provider_returns_expected_total() {
        let dir = tempdir().unwrap();
        let manifest = Manifest::open(&dir.path().join("manifest.db")).unwrap();
        let file = sample_file(FileStatus::Active);
        manifest.add_file(&file).unwrap();
        manifest
            .add_fragment(&sample_fragment(file.id.clone(), 0, "google_drive"))
            .unwrap();
        manifest
            .add_fragment(&sample_fragment(file.id.clone(), 1, "google_drive"))
            .unwrap();
        manifest
            .add_fragment(&sample_fragment(file.id.clone(), 2, "dropbox"))
            .unwrap();

        assert_eq!(
            manifest
                .count_fragments_for_provider("google_drive")
                .unwrap(),
            2
        );
        assert_eq!(manifest.count_fragments_for_provider("dropbox").unwrap(), 1);
    }

    #[test]
    fn open_creates_db_and_schema() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("manifest.db");

        let manifest = Manifest::open(&db_path).unwrap();
        let files = manifest.list_files().unwrap();

        assert!(db_path.exists());
        assert!(files.is_empty());
    }

    #[test]
    fn add_and_retrieve_file() {
        let dir = tempdir().unwrap();
        let manifest = Manifest::open(&dir.path().join("manifest.db")).unwrap();
        let file = sample_file(FileStatus::Active);

        manifest.add_file(&file).unwrap();
        let retrieved = manifest.get_file(&file.id).unwrap();

        assert_eq!(retrieved.id, file.id);
        assert_eq!(retrieved.original_name, file.original_name);
        assert_eq!(retrieved.file_hash, file.file_hash);
    }

    #[test]
    fn add_and_retrieve_fragments() {
        let dir = tempdir().unwrap();
        let manifest = Manifest::open(&dir.path().join("manifest.db")).unwrap();
        let file = sample_file(FileStatus::Active);
        manifest.add_file(&file).unwrap();

        let fragment_a = sample_fragment(file.id.clone(), 0, "google_drive");
        let fragment_b = sample_fragment(file.id.clone(), 1, "dropbox");
        manifest.add_fragment(&fragment_a).unwrap();
        manifest.add_fragment(&fragment_b).unwrap();

        let fragments = manifest.get_fragments(&file.id).unwrap();

        assert_eq!(fragments.len(), 2);
        assert_eq!(fragments[0].provider, "google_drive");
        assert_eq!(fragments[1].provider, "dropbox");
    }

    #[test]
    fn add_and_retrieve_chunk_metadata() {
        let dir = tempdir().unwrap();
        let manifest = Manifest::open(&dir.path().join("manifest.db")).unwrap();
        let file = sample_file(FileStatus::Active);
        manifest.add_file(&file).unwrap();
        manifest
            .add_chunk_metadata(&ChunkMetadata {
                file_id: file.id.clone(),
                chunk_index: 0,
                encoding_scheme: EncodingScheme::ReedSolomon,
                threshold: 5,
                total_shards: 7,
                shard_size: 128,
                encrypted_len: 612,
            })
            .unwrap();

        let metadata = manifest.get_chunk_metadata(&file.id).unwrap();

        assert_eq!(metadata.len(), 1);
        assert_eq!(metadata[0].encoding_scheme, EncodingScheme::ReedSolomon);
        assert_eq!(metadata[0].threshold, 5);
        assert_eq!(metadata[0].total_shards, 7);
        assert_eq!(metadata[0].encrypted_len, 612);
    }

    #[test]
    fn expected_fragments_sums_variable_chunk_totals() {
        let dir = tempdir().unwrap();
        let mut manifest = Manifest::open(&dir.path().join("manifest.db")).unwrap();
        let file = sample_file(FileStatus::Active);
        manifest.add_file(&file).unwrap();

        let chunk_zero = ChunkMetadata {
            file_id: file.id.clone(),
            chunk_index: 0,
            encoding_scheme: EncodingScheme::ReedSolomon,
            threshold: 5,
            total_shards: 7,
            shard_size: 128,
            encrypted_len: 612,
        };
        let chunk_one = ChunkMetadata {
            file_id: file.id.clone(),
            chunk_index: 1,
            encoding_scheme: EncodingScheme::ReedSolomon,
            threshold: 5,
            total_shards: 5,
            shard_size: 128,
            encrypted_len: 612,
        };
        let fragments = (0..7)
            .map(|index| sample_fragment(file.id.clone(), index, "google_drive"))
            .collect::<Vec<_>>();
        manifest
            .add_chunk_with_fragments(&chunk_zero, &fragments)
            .unwrap();
        manifest.add_chunk_metadata(&chunk_one).unwrap();

        assert_eq!(manifest.expected_fragments_for_file(&file).unwrap(), 12);
        assert_eq!(manifest.required_fragments_for_file(&file).unwrap(), 10);
    }

    #[test]
    fn list_returns_only_active_files() {
        let dir = tempdir().unwrap();
        let manifest = Manifest::open(&dir.path().join("manifest.db")).unwrap();
        let active = sample_file(FileStatus::Active);
        let uploading = sample_file(FileStatus::Uploading);
        let deleted = sample_file(FileStatus::Deleted);

        manifest.add_file(&active).unwrap();
        manifest.add_file(&uploading).unwrap();
        manifest.add_file(&deleted).unwrap();

        let files = manifest.list_files().unwrap();

        assert_eq!(files.len(), 1);
        assert_eq!(files[0].id, active.id);
    }

    #[test]
    fn get_uploading_files_returns_only_uploading_rows() {
        let dir = tempdir().unwrap();
        let manifest = Manifest::open(&dir.path().join("manifest.db")).unwrap();
        let uploading = sample_file(FileStatus::Uploading);
        let active = sample_file(FileStatus::Active);
        manifest.add_file(&uploading).unwrap();
        manifest.add_file(&active).unwrap();

        let files = manifest.get_uploading_files().unwrap();

        assert_eq!(files.len(), 1);
        assert_eq!(files[0].id, uploading.id);
    }

    #[test]
    fn update_file_status_changes_stored_value() {
        let dir = tempdir().unwrap();
        let manifest = Manifest::open(&dir.path().join("manifest.db")).unwrap();
        let file = sample_file(FileStatus::Uploading);
        manifest.add_file(&file).unwrap();

        manifest
            .update_file_status(&file.id, FileStatus::Active)
            .unwrap();
        let updated = manifest.get_file(&file.id).unwrap();

        assert!(matches!(updated.status, FileStatus::Active));
    }

    #[test]
    fn get_non_existent_file_returns_not_found() {
        let dir = tempdir().unwrap();
        let manifest = Manifest::open(&dir.path().join("manifest.db")).unwrap();

        let err = manifest.get_file("missing").unwrap_err();

        assert!(matches!(err, KeplrError::NotFound(id) if id == "missing"));
    }

    #[test]
    fn find_active_file_by_hash_returns_only_active_match() {
        let dir = tempdir().unwrap();
        let manifest = Manifest::open(&dir.path().join("manifest.db")).unwrap();
        let active = sample_file(FileStatus::Active);
        let uploading = sample_file(FileStatus::Uploading);

        manifest.add_file(&uploading).unwrap();
        manifest.add_file(&active).unwrap();

        let found = manifest.find_active_file_by_hash("hash").unwrap().unwrap();

        assert_eq!(found.id, active.id);
    }
}
