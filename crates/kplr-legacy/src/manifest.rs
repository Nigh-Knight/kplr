use crate::{
    Error, Result, MAX_CHUNKS, MAX_ENCRYPTED_BYTES, MAX_FILE_BYTES, MAX_FRAGMENTS,
    MAX_FRAGMENT_BYTES, MAX_SHARD_WORK_BYTES,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use rusqlite::{limits::Limit, Connection, OpenFlags, Row};
use rustix::fs::{open, Mode, OFlags};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::Read,
    os::unix::ffi::OsStrExt,
    path::Path,
};

const MAX_MANIFEST_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scheme {
    Shamir,
    ReedSolomon,
}

pub(crate) struct Fragment {
    pub id: String,
    pub index: usize,
    pub size: usize,
    pub hash: [u8; 32],
}

pub(crate) struct Chunk {
    pub scheme: Scheme,
    pub k: usize,
    pub n: usize,
    pub shard_size: usize,
    pub encrypted_len: usize,
    pub fragments: Vec<Fragment>,
}

pub(crate) struct Record {
    pub size: usize,
    pub hash: [u8; 32],
    pub salt: [u8; 16],
    pub chunks: Vec<Chunk>,
}

pub(crate) fn load(path: &Path, id: &str) -> Result<Record> {
    if !is_uuid(id) {
        return Err(Error::Manifest);
    }
    let conn = open_readonly(path)?;
    require_table(&conn, "files")?;
    require_table(&conn, "fragments")?;
    let mut stmt = conn.prepare("SELECT file_size, file_hash, threshold, total_shards, kdf_salt FROM files WHERE id=?1 LIMIT 2")?;
    let mut rows = stmt.query([id])?;
    let row = rows.next()?.ok_or(Error::NotFound)?;
    let size = number(row, 0)?;
    if size > MAX_FILE_BYTES {
        return Err(Error::Limit);
    }
    let file_hash = hash(row.get::<_, String>(1)?)?;
    let k = number(row, 2)?;
    let n = number(row, 3)?;
    validate_threshold(k, n)?;
    let salt_text: String = row.get(4)?;
    if salt_text.len() != 24 {
        return Err(Error::Manifest);
    }
    let salt: [u8; 16] = STANDARD
        .decode(salt_text)
        .map_err(|_| Error::Manifest)?
        .try_into()
        .map_err(|_| Error::Manifest)?;
    if rows.next()?.is_some() {
        return Err(Error::Manifest);
    }
    let mut chunks = BTreeMap::new();
    if table_exists(&conn, "chunk_metadata")? {
        require_table(&conn, "chunk_metadata")?;
        let mut stmt = conn.prepare("SELECT chunk_index, encoding_scheme, threshold, total_shards, shard_size, encrypted_len FROM chunk_metadata WHERE file_id=?1 LIMIT 257")?;
        let mut rows = stmt.query([id])?;
        while let Some(row) = rows.next()? {
            let index = number(row, 0)?;
            if index >= MAX_CHUNKS {
                return Err(Error::Limit);
            }
            let scheme = match row.get::<_, String>(1)?.as_str() {
                "shamir" => Scheme::Shamir,
                "reed_solomon" => Scheme::ReedSolomon,
                _ => return Err(Error::Manifest),
            };
            let chunk = Chunk {
                scheme,
                k: number(row, 2)?,
                n: number(row, 3)?,
                shard_size: number(row, 4)?,
                encrypted_len: number(row, 5)?,
                fragments: Vec::new(),
            };
            validate_threshold(chunk.k, chunk.n)?;
            if chunks.insert(index, chunk).is_some() {
                return Err(Error::Manifest);
            }
        }
    }
    let has_index: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('fragments') WHERE name='chunk_index')",
        [],
        |row| row.get(0),
    )?;
    let query = if has_index {
        "SELECT id, chunk_index, fragment_index, fragment_size, fragment_hash FROM fragments WHERE file_id=?1 LIMIT 8193"
    } else {
        "SELECT id, 0, fragment_index, fragment_size, fragment_hash FROM fragments WHERE file_id=?1 LIMIT 8193"
    };
    let mut stmt = conn.prepare(query)?;
    let mut rows = stmt.query([id])?;
    let mut ids = BTreeSet::new();
    while let Some(row) = rows.next()? {
        if ids.len() == MAX_FRAGMENTS {
            return Err(Error::Limit);
        }
        let fragment_id: String = row.get(0)?;
        if !is_uuid(&fragment_id) || !ids.insert(fragment_id.clone()) {
            return Err(Error::Manifest);
        }
        let index = number(row, 1)?;
        if index >= MAX_CHUNKS {
            return Err(Error::Limit);
        }
        // No row for this chunk means the original whole-payload Shamir format.
        let chunk = chunks.entry(index).or_insert_with(|| Chunk {
            scheme: Scheme::Shamir,
            k,
            n,
            shard_size: 0,
            encrypted_len: 0,
            fragments: Vec::new(),
        });
        let fragment = Fragment {
            id: fragment_id,
            index: number(row, 2)?,
            size: number(row, 3)?,
            hash: hash(row.get(4)?)?,
        };
        if fragment.index >= chunk.n || chunk.fragments.iter().any(|f| f.index == fragment.index) {
            return Err(Error::Manifest);
        }
        if fragment.size > MAX_FRAGMENT_BYTES {
            return Err(Error::Limit);
        }
        chunk.fragments.push(fragment);
    }
    if chunks.is_empty() {
        return Err(Error::InsufficientFragments);
    }
    for (expected, (index, chunk)) in chunks.iter_mut().enumerate() {
        if *index != expected {
            return Err(Error::Manifest);
        }
        validate_chunk(chunk)?;
        chunk.fragments.sort_by_key(|f| f.index);
    }
    Ok(Record {
        size,
        hash: file_hash,
        salt,
        chunks: chunks.into_values().collect(),
    })
}

fn validate_chunk(chunk: &Chunk) -> Result<()> {
    if chunk.fragments.len() < chunk.k {
        return Err(Error::InsufficientFragments);
    }
    let size = chunk.fragments[0].size;
    if size == 0 || chunk.fragments.iter().any(|f| f.size != size) {
        return Err(Error::Manifest);
    }
    let work = match chunk.scheme {
        Scheme::Shamir => {
            if size < 29
                || (chunk.shard_size != 0 && chunk.shard_size != size)
                || (chunk.encrypted_len != 0 && chunk.encrypted_len != size - 1)
                || ((chunk.shard_size == 0) != (chunk.encrypted_len == 0))
            {
                return Err(Error::Manifest);
            }
            // sharks clones shares while interpolating: budget three copies.
            size.checked_mul(chunk.k).and_then(|v| v.checked_mul(3))
        }
        Scheme::ReedSolomon => {
            if chunk.shard_size != size
                || !(28..=MAX_ENCRYPTED_BYTES).contains(&chunk.encrypted_len)
                || chunk.encrypted_len.div_ceil(chunk.k) != size
            {
                return Err(Error::Manifest);
            }
            size.checked_mul(chunk.n)
        }
    }
    .ok_or(Error::Limit)?;
    if work > MAX_SHARD_WORK_BYTES {
        return Err(Error::Limit);
    }
    Ok(())
}

fn validate_threshold(k: usize, n: usize) -> Result<()> {
    if k < 2 || k > n || n > 255 {
        return Err(Error::Manifest);
    }
    Ok(())
}

fn number(row: &Row<'_>, index: usize) -> Result<usize> {
    usize::try_from(row.get::<_, i64>(index)?).map_err(|_| Error::Manifest)
}

fn hash(text: String) -> Result<[u8; 32]> {
    let mut bytes = [0; 32];
    hex::decode_to_slice(text, &mut bytes).map_err(|_| Error::Manifest)?;
    Ok(bytes)
}

fn is_uuid(text: &str) -> bool {
    text.len() == 36
        && text.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
            }
        })
}

fn table_exists(conn: &Connection, name: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name=?1)",
        [name],
        |r| r.get(0),
    )?)
}

fn require_table(conn: &Connection, name: &str) -> Result<()> {
    let (kind, sql): (String, String) = conn.query_row(
        "SELECT type, sql FROM sqlite_schema WHERE name=?1",
        [name],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if kind != "table" || !sql.to_ascii_uppercase().starts_with("CREATE TABLE ") {
        return Err(Error::Manifest);
    }
    Ok(())
}

fn open_readonly(path: &Path) -> Result<Connection> {
    let fd = open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| Error::Input)?;
    let mut file = File::from(fd);
    let stat = file.metadata().map_err(|_| Error::Input)?;
    if !stat.is_file() {
        return Err(Error::UnsafePath);
    }
    if stat.len() > MAX_MANIFEST_BYTES {
        return Err(Error::Limit);
    }
    let mut header = [0; 100];
    file.read_exact(&mut header).map_err(|_| Error::Manifest)?;
    // immutable SQLite avoids journal/SHM creation, but is ONLY safe for a closed export.
    // Do not silently ignore WAL data or perform hot-journal recovery on an original.
    if &header[..16] != b"SQLite format 3\0" || header[18] != 1 || header[19] != 1 {
        return Err(Error::ManifestSnapshot);
    }
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut sidecar = path.as_os_str().to_os_string();
        sidecar.push(suffix);
        match std::fs::symlink_metadata(sidecar) {
            Ok(_) => return Err(Error::ManifestSnapshot),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err(Error::Input),
        }
    }
    let absolute = std::fs::canonicalize(path).map_err(|_| Error::Input)?;
    let mut uri = String::from("file:");
    // Encode bytes including '?' and '#': a path can never inject SQLite URI options.
    for b in absolute.as_os_str().as_bytes() {
        use std::fmt::Write;
        write!(&mut uri, "%{b:02X}").map_err(|_| Error::Input)?;
    }
    uri.push_str("?mode=ro&immutable=1");
    let conn = Connection::open_with_flags(
        uri,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, 64 * 1024);
    conn.set_limit(Limit::SQLITE_LIMIT_SQL_LENGTH, 64 * 1024);
    conn.set_limit(Limit::SQLITE_LIMIT_COLUMN, 64);
    conn.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0);
    let mut calls = 0usize;
    conn.progress_handler(
        1000,
        Some(move || {
            calls += 1;
            calls > 100_000
        }),
    );
    conn.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF; PRAGMA cache_size=-2048; PRAGMA temp_store=MEMORY;")?;
    Ok(conn)
}
