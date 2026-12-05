use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::Path,
};

pub const MAX_UPLOAD: u64 = 32 * 1024 * 1024;
pub const MAX_CONFIG: u64 = 1024 * 1024;

pub fn read_bounded(path: &Path, cap: u64, private: bool) -> io::Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(io::Error::other(
            "expected a regular file, not a symlink or device",
        ));
    }
    if metadata.len() > cap {
        return Err(io::Error::other("file exceeds the supported size limit"));
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // O_NONBLOCK avoids waiting on a FIFO substituted after the initial metadata check.
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > cap {
        return Err(io::Error::other(
            "file is not regular or exceeds the supported size limit",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if private && metadata.permissions().mode() & 0o077 != 0 {
            return Err(io::Error::other(
                "config must be private: run chmod 600 on the explicit config path",
            ));
        }
    }
    #[cfg(not(unix))]
    let _ = private;
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(cap + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > cap {
        return Err(io::Error::other(
            "file grew beyond the supported size limit",
        ));
    }
    Ok(bytes)
}

/// Reserve exclusively before doing remote work, so recovery never overwrites a file.
pub fn create_private(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

pub fn persist(mut file: File, path: &Path, bytes: &[u8]) -> io::Result<()> {
    file.write_all(bytes)?;
    file.sync_all()?;
    #[cfg(unix)]
    {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        File::open(parent)?.sync_all()?;
    }
    Ok(())
}

/// Terminal control bytes never pass from metadata into rendered output.
pub fn text(value: &str) -> String {
    value
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(240)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exclusive_private_creation_and_bounded_input() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("synthetic");
        persist(create_private(&path).unwrap(), &path, b"test").unwrap();
        assert!(create_private(&path).is_err());
        assert_eq!(read_bounded(&path, 4, true).unwrap(), b"test");
        assert!(read_bounded(&path, 3, false).is_err());
        #[cfg(unix)]
        {
            use std::os::unix::fs::{symlink, PermissionsExt};
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
            assert!(read_bounded(&path, 4, true).is_err());
            let link = dir.path().join("link");
            symlink(&path, &link).unwrap();
            assert!(read_bounded(&link, 4, false).is_err());
            assert!(create_private(&link).is_err());
        }
    }
    #[test]
    fn oversized_sparse_file_rejected_without_reading() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("large");
        create_private(&path)
            .unwrap()
            .set_len(MAX_UPLOAD + 1)
            .unwrap();
        assert!(read_bounded(&path, MAX_UPLOAD, false).is_err());
    }
    #[test]
    fn metadata_cannot_inject_terminal_commands() {
        assert_eq!(text("hello\x1b[31m\n\u{202e}world"), "hello[31mworld");
    }
}
