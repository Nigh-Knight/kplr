//! Synthetic compatibility fixtures only; not evidence of personal/live-library recovery.
use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::{engine::general_purpose::STANDARD, Engine};
use kplr_legacy::{recover, Error, MAX_FILE_BYTES};
use reed_solomon_erasure::galois_8::ReedSolomon;
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use sharks::Sharks;
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    os::unix::fs::{symlink, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
};
use tempfile::TempDir;

const ID: &str = "10000000-0000-4000-8000-000000000001";
const PASSWORD: &[u8] = b"synthetic passphrase, never personal";
const SALT: [u8; 16] = [17; 16];

#[derive(Clone, Copy)]
enum Coding {
    OldShamir,
    Shamir,
    Rs(usize, usize),
}

struct Fixture {
    _dir: TempDir,
    db: PathBuf,
    fragments: PathBuf,
    output: PathBuf,
    ids: Vec<Vec<String>>,
    plain: Vec<u8>,
}

fn hash(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

fn key() -> &'static [u8; 32] {
    static KEY: OnceLock<[u8; 32]> = OnceLock::new();
    KEY.get_or_init(|| {
        let mut key = [0; 32];
        Argon2::new(
            Algorithm::Argon2id,
            Version::V0x13,
            Params::new(65536, 3, 4, Some(32)).unwrap(),
        )
        .hash_password_into(PASSWORD, &SALT, &mut key)
        .unwrap();
        key
    })
}

impl Fixture {
    fn new(chunks: &[(Coding, Vec<u8>)], old_schema: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        // URI-sensitive characters must be treated as path bytes, not connection options.
        let db = dir.path().join("fixture ?#%.db");
        let fragments = dir.path().join("fragments");
        fs::create_dir(&fragments).unwrap();
        let output = dir.path().join("recovered");
        let conn = Connection::open(&db).unwrap();
        conn.execute_batch("CREATE TABLE files (id TEXT PRIMARY KEY, original_name TEXT NOT NULL, file_size INTEGER NOT NULL, file_hash TEXT NOT NULL, threshold INTEGER NOT NULL, total_shards INTEGER NOT NULL, kdf_salt TEXT NOT NULL, created_at TEXT NOT NULL, status TEXT NOT NULL);") .unwrap();
        let chunk_column = if old_schema {
            ""
        } else {
            "chunk_index INTEGER NOT NULL DEFAULT 0,"
        };
        conn.execute_batch(&format!("CREATE TABLE fragments (id TEXT PRIMARY KEY, file_id TEXT NOT NULL, {chunk_column} fragment_index INTEGER NOT NULL, provider TEXT NOT NULL, provider_file_id TEXT NOT NULL, fragment_size INTEGER NOT NULL, fragment_hash TEXT NOT NULL);")).unwrap();
        if !old_schema {
            conn.execute_batch("CREATE TABLE chunk_metadata (file_id TEXT NOT NULL, chunk_index INTEGER NOT NULL, encoding_scheme TEXT NOT NULL, threshold INTEGER NOT NULL, total_shards INTEGER NOT NULL, shard_size INTEGER NOT NULL, encrypted_len INTEGER NOT NULL, PRIMARY KEY(file_id, chunk_index));").unwrap();
        }
        let plain: Vec<u8> = chunks
            .iter()
            .flat_map(|(_, data)| data.iter().copied())
            .collect();
        conn.execute(
            "INSERT INTO files VALUES (?1, ?2, ?3, ?4, 2, 3, ?5, 'synthetic', 'active')",
            params![
                ID,
                "../../must-not-be-an-output",
                plain.len(),
                hash(&plain),
                STANDARD.encode(SALT)
            ],
        )
        .unwrap();
        let mut ids = Vec::new();
        for (chunk, (coding, data)) in chunks.iter().enumerate() {
            let compressed = zstd::encode_all(data.as_slice(), 3).unwrap();
            let nonce = [chunk as u8 + 1; 12];
            let mut encrypted = nonce.to_vec();
            encrypted.extend(
                Aes256Gcm::new_from_slice(key())
                    .unwrap()
                    .encrypt(Nonce::from_slice(&nonce), compressed.as_slice())
                    .unwrap(),
            );
            let (k, n, name, shards) = match coding {
                Coding::OldShamir | Coding::Shamir => (
                    2,
                    3,
                    "shamir",
                    Sharks(2)
                        .dealer(&encrypted)
                        .take(3)
                        .map(|s| Vec::from(&s))
                        .collect::<Vec<_>>(),
                ),
                Coding::Rs(k, n) => {
                    let len = encrypted.len().div_ceil(*k).max(1);
                    let mut shards = vec![vec![0; len]; *n];
                    for (i, b) in encrypted.iter().enumerate() {
                        shards[i / len][i % len] = *b;
                    }
                    if n > k {
                        ReedSolomon::new(*k, n - k)
                            .unwrap()
                            .encode(&mut shards)
                            .unwrap();
                    }
                    (*k, *n, "reed_solomon", shards)
                }
            };
            if !old_schema && !matches!(coding, Coding::OldShamir) {
                conn.execute(
                    "INSERT INTO chunk_metadata VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![ID, chunk, name, k, n, shards[0].len(), encrypted.len()],
                )
                .unwrap();
            }
            let mut chunk_ids = Vec::new();
            for (index, shard) in shards.into_iter().enumerate() {
                let id = format!("20000000-0000-4000-8000-{:012x}", chunk * 256 + index + 1);
                fs::write(fragments.join(&id), &shard).unwrap();
                let remote = "../../provider-data-is-never-a-local-path";
                if old_schema {
                    assert_eq!(chunk, 0);
                    conn.execute(
                        "INSERT INTO fragments VALUES (?1, ?2, ?3, 'never-contact', ?4, ?5, ?6)",
                        params![id, ID, index, remote, shard.len(), hash(&shard)],
                    )
                    .unwrap();
                } else {
                    conn.execute("INSERT INTO fragments VALUES (?1, ?2, ?3, ?4, 'never-contact', ?5, ?6, ?7)", params![id, ID, chunk, index, remote, shard.len(), hash(&shard)]).unwrap();
                }
                chunk_ids.push(id);
            }
            ids.push(chunk_ids);
        }
        drop(conn);
        Self {
            _dir: dir,
            db,
            fragments,
            output,
            ids,
            plain,
        }
    }

    fn run(&self) -> Result<kplr_legacy::RecoveryReport, Error> {
        recover(&self.db, &self.fragments, ID, PASSWORD, &self.output)
    }

    fn sql(&self, sql: &str) {
        Connection::open(&self.db)
            .unwrap()
            .execute_batch(sql)
            .unwrap();
    }
    fn remove(&self, chunk: usize, index: usize) {
        fs::remove_file(self.path(chunk, index)).unwrap();
    }
    fn path(&self, chunk: usize, index: usize) -> PathBuf {
        self.fragments.join(&self.ids[chunk][index])
    }

    fn assert_success(&self) {
        let before = snapshot(self._dir.path());
        let report = self.run().unwrap();
        assert_eq!(report.bytes, self.plain.len());
        assert_eq!(report.chunks, self.ids.len());
        assert_eq!(fs::read(&self.output).unwrap(), self.plain);
        assert_eq!(
            fs::metadata(&self.output).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let mut after = snapshot(self._dir.path());
        after.remove(Path::new("recovered"));
        assert_eq!(
            before, after,
            "inputs and directory entries must remain unchanged"
        );
    }

    fn assert_failure(&self) -> Error {
        let before = snapshot(self._dir.path());
        let err = self.run().unwrap_err();
        assert!(!self.output.exists());
        assert_eq!(before, snapshot(self._dir.path()));
        err
    }
}

fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn visit(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let ty = fs::symlink_metadata(&path).unwrap().file_type();
            if ty.is_dir() {
                visit(root, &path, out);
            } else if ty.is_file() {
                out.insert(
                    path.strip_prefix(root).unwrap().to_owned(),
                    fs::read(path).unwrap(),
                );
            } else if ty.is_symlink() {
                out.insert(
                    path.strip_prefix(root).unwrap().to_owned(),
                    fs::read_link(path)
                        .unwrap()
                        .as_os_str()
                        .as_encoded_bytes()
                        .to_vec(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    visit(dir, dir, &mut out);
    out
}

fn small(coding: Coding) -> Fixture {
    Fixture::new(
        &[(coding, b"synthetic backup bytes\0\xff".repeat(20))],
        false,
    )
}

#[test]
fn old_schema_shamir_all_two_of_three_subsets() {
    for missing in 0..3 {
        let f = Fixture::new(
            &[(
                Coding::OldShamir,
                b"old manifest without chunk tables".repeat(10),
            )],
            true,
        );
        f.remove(0, missing);
        f.assert_success();
    }
}

#[test]
fn reed_solomon_all_five_of_seven_subsets() {
    let f = small(Coding::Rs(5, 7));
    let originals: Vec<_> = (0..7).map(|i| fs::read(f.path(0, i)).unwrap()).collect();
    for a in 0..7 {
        for b in (a + 1)..7 {
            f.remove(0, a);
            f.remove(0, b);
            f.assert_success();
            fs::remove_file(&f.output).unwrap();
            fs::write(f.path(0, a), &originals[a]).unwrap();
            fs::write(f.path(0, b), &originals[b]).unwrap();
        }
    }
}

#[test]
fn mixed_chunks_and_missing_metadata_row_fallback() {
    let f = Fixture::new(
        &[
            (Coding::Rs(5, 7), b"first chunk".repeat(30)),
            (Coding::OldShamir, b"second chunk".repeat(30)),
            (Coding::Shamir, b"third chunk".repeat(30)),
            (Coding::Rs(5, 5), b"last chunk".repeat(30)),
        ],
        false,
    );
    f.remove(0, 0);
    f.remove(0, 6);
    f.remove(1, 1);
    f.remove(2, 0);
    f.assert_success();
}

#[test]
fn no_metadata_table_with_chunk_index_and_empty_content() {
    let f = Fixture::new(&[(Coding::OldShamir, Vec::new())], false);
    f.sql("DROP TABLE chunk_metadata");
    f.assert_success();
}

#[test]
fn corrupt_fragments_can_be_skipped_but_threshold_is_required() {
    for coding in [Coding::Shamir, Coding::Rs(5, 7)] {
        let f = small(coding);
        let mut bad = fs::read(f.path(0, 0)).unwrap();
        bad[4] ^= 1;
        fs::write(f.path(0, 0), bad).unwrap();
        f.assert_success();
        fs::remove_file(&f.output).unwrap();
        f.remove(0, 1);
        f.remove(0, 2);
        assert!(matches!(f.assert_failure(), Error::InsufficientFragments));
    }
}

#[test]
fn wrong_password_leaves_no_output_or_modified_inputs() {
    let f = small(Coding::Rs(5, 7));
    let before = snapshot(f._dir.path());
    assert!(matches!(
        recover(&f.db, &f.fragments, ID, b"wrong", &f.output),
        Err(Error::Authentication)
    ));
    assert_eq!(snapshot(f._dir.path()), before);
}

#[test]
fn authenticated_tampering_is_not_hidden_by_fragment_hash() {
    let f = small(Coding::Shamir);
    // Re-hash every corrupted share to get past fragment integrity checks.
    let conn = Connection::open(&f.db).unwrap();
    for i in 0..3 {
        let mut bytes = fs::read(f.path(0, i)).unwrap();
        bytes[20] ^= 1;
        fs::write(f.path(0, i), &bytes).unwrap();
        conn.execute(
            "UPDATE fragments SET fragment_hash=?1 WHERE id=?2",
            params![hash(&bytes), f.ids[0][i]],
        )
        .unwrap();
    }
    drop(conn);
    assert!(matches!(f.assert_failure(), Error::Authentication));
}

#[test]
fn duplicate_shamir_coordinates_do_not_count_towards_threshold() {
    let f = small(Coding::Shamir);
    let bytes = fs::read(f.path(0, 0)).unwrap();
    fs::write(f.path(0, 1), &bytes).unwrap();
    Connection::open(&f.db)
        .unwrap()
        .execute(
            "UPDATE fragments SET fragment_hash=?1 WHERE id=?2",
            params![hash(&bytes), f.ids[0][1]],
        )
        .unwrap();
    f.remove(0, 2);
    assert!(matches!(f.assert_failure(), Error::InsufficientFragments));
}

#[test]
fn malformed_metadata_fails_before_output_creation() {
    for sql in [
        "UPDATE files SET file_size=-1",
        "UPDATE files SET threshold=0",
        "UPDATE files SET total_shards=256",
        "UPDATE files SET kdf_salt='AA=='",
        "UPDATE files SET file_hash='not a hash'",
        "UPDATE chunk_metadata SET encoding_scheme='future_codec'",
        "UPDATE chunk_metadata SET encrypted_len=0",
        "UPDATE chunk_metadata SET encrypted_len=9223372036854775807",
        "UPDATE chunk_metadata SET shard_size=-1",
        "UPDATE chunk_metadata SET shard_size=9223372036854775807",
        "UPDATE chunk_metadata SET threshold=1",
        "UPDATE chunk_metadata SET total_shards=256",
        "UPDATE fragments SET fragment_size=-1",
        "UPDATE fragments SET fragment_size=9223372036854775807",
        "UPDATE fragments SET fragment_index=0",
        "UPDATE fragments SET fragment_index=255",
        "UPDATE fragments SET fragment_hash='bad'",
        "UPDATE fragments SET id='../outside' WHERE fragment_index=0",
        "UPDATE fragments SET id='/absolute' WHERE fragment_index=0",
        "UPDATE chunk_metadata SET chunk_index=256",
        "UPDATE fragments SET chunk_index=256",
        "UPDATE chunk_metadata SET chunk_index=1; UPDATE fragments SET chunk_index=1",
        "INSERT INTO chunk_metadata VALUES ('10000000-0000-4000-8000-000000000001', 1, 'shamir', 2, 3, 0, 0)",
    ] {
        let f = small(Coding::Rs(5, 7));
        f.sql(sql);
        f.assert_failure();
    }
}

#[test]
fn file_size_hash_and_decompression_limits_are_enforced() {
    let f = small(Coding::Shamir);
    f.sql(&format!(
        "UPDATE files SET file_size={}",
        MAX_FILE_BYTES + 1
    ));
    assert!(matches!(f.assert_failure(), Error::Limit));
    f.sql("UPDATE files SET file_size=1");
    assert!(matches!(f.assert_failure(), Error::Limit));
    f.sql(&format!("UPDATE files SET file_size={}", f.plain.len() + 1));
    assert!(matches!(f.assert_failure(), Error::Integrity));
    f.sql(&format!(
        "UPDATE files SET file_size={}, file_hash='{}'",
        f.plain.len(),
        "00".repeat(32)
    ));
    assert!(matches!(f.assert_failure(), Error::Integrity));
}

#[test]
fn missing_file_or_fragments_are_not_success() {
    let f = small(Coding::Rs(5, 7));
    f.remove(0, 0);
    f.remove(0, 1);
    f.remove(0, 2);
    assert!(matches!(f.assert_failure(), Error::InsufficientFragments));
    assert!(matches!(
        recover(
            &f.db,
            &f.fragments,
            "10000000-0000-4000-8000-000000000002",
            PASSWORD,
            &f.output
        ),
        Err(Error::NotFound)
    ));
    f.sql("DELETE FROM fragments; DELETE FROM chunk_metadata");
    assert!(matches!(f.assert_failure(), Error::InsufficientFragments));
}

#[test]
fn existing_output_and_symlinks_are_never_overwritten() {
    let f = small(Coding::Shamir);
    fs::write(&f.output, b"KEEP").unwrap();
    assert!(matches!(f.run(), Err(Error::OutputExists)));
    assert_eq!(fs::read(&f.output).unwrap(), b"KEEP");
    fs::remove_file(&f.output).unwrap();
    let outside = f._dir.path().join("unrelated");
    fs::write(&outside, b"original").unwrap();
    symlink(&outside, &f.output).unwrap();
    assert!(matches!(f.run(), Err(Error::OutputExists)));
    assert_eq!(fs::read(&outside).unwrap(), b"original");
    fs::remove_file(&f.output).unwrap();
    symlink(f._dir.path().join("nonexistent"), &f.output).unwrap();
    assert!(matches!(f.run(), Err(Error::OutputExists)));
    assert!(!f._dir.path().join("nonexistent").exists());
}

#[test]
fn fragment_and_directory_symlinks_are_rejected() {
    let f = small(Coding::Shamir);
    let original = f._dir.path().join("outside-fragments");
    fs::rename(f.path(0, 0), &original).unwrap();
    symlink(&original, f.path(0, 0)).unwrap();
    assert!(matches!(f.assert_failure(), Error::UnsafePath));
    let link = f._dir.path().join("directory-link");
    symlink(&f.fragments, &link).unwrap();
    assert!(matches!(
        recover(&f.db, &link, ID, PASSWORD, &f.output),
        Err(Error::UnsafePath)
    ));
}

#[test]
fn wal_and_sidecar_manifests_are_rejected_without_mutation() {
    let f = small(Coding::Shamir);
    f.sql("PRAGMA journal_mode=WAL;");
    assert!(matches!(f.assert_failure(), Error::ManifestSnapshot));
    f.sql("PRAGMA journal_mode=DELETE;");
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut sidecar = f.db.as_os_str().to_os_string();
        sidecar.push(suffix);
        fs::write(&sidecar, b"leave alone").unwrap();
        assert!(matches!(f.assert_failure(), Error::ManifestSnapshot));
        fs::remove_file(sidecar).unwrap();
    }
}

#[test]
fn cli_requires_explicit_paths_and_uses_only_stdin_for_secret() {
    let f = small(Coding::Shamir);
    let before = snapshot(f._dir.path());
    let mut child = Command::new(env!("CARGO_BIN_EXE_kplr-legacy-recover"))
        .args(["--manifest"])
        .arg(&f.db)
        .arg("--fragments")
        .arg(&f.fragments)
        .args(["--file-id", ID, "--output"])
        .arg(&f.output)
        .arg("--passphrase-stdin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(PASSWORD).unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(fs::read(&f.output).unwrap(), f.plain);
    let mut after = snapshot(f._dir.path());
    after.remove(Path::new("recovered"));
    assert_eq!(before, after);
    for args in [vec![], vec!["--passphrase", "do-not-print-this"]] {
        let result = Command::new(env!("CARGO_BIN_EXE_kplr-legacy-recover"))
            .args(args)
            .output()
            .unwrap();
        assert!(!result.status.success());
        assert!(!String::from_utf8_lossy(&result.stderr).contains("do-not-print-this"));
    }
}
