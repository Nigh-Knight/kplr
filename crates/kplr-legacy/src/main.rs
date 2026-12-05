use kplr_legacy::{recover, MAX_PASSPHRASE_BYTES};
use std::{ffi::OsString, io::Read, path::PathBuf, process::ExitCode};
use zeroize::Zeroizing;

const USAGE: &str = "kplr-legacy-recover --manifest SNAPSHOT.db --fragments DIRECTORY --file-id UUID --output NEW_FILE --passphrase-stdin\n\nOffline only. Reads a bounded UTF-8 passphrase from stdin until EOF; removes one final LF or CRLF.\nUse a hidden shell prompt or a secure input pipe. No passphrase flags, environment fallback,\nprovider access, or default personal-state paths. Inputs must be stable local exports.\nOutput is create-new only. See docs/LEGACY-RECOVERY.md for format and resource limits.";

struct Args {
    manifest: PathBuf,
    fragments: PathBuf,
    file_id: String,
    output: PathBuf,
}

fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Args, &'static str> {
    let mut args = args.into_iter();
    let (mut manifest, mut fragments, mut file_id, mut output) = (None, None, None, None);
    let mut stdin = false;
    while let Some(flag) = args.next() {
        if flag == "--passphrase-stdin" && !stdin {
            stdin = true;
            continue;
        }
        let slot = match flag.to_str() {
            Some("--manifest") => &mut manifest,
            Some("--fragments") => &mut fragments,
            Some("--file-id") => &mut file_id,
            Some("--output") => &mut output,
            _ => return Err("unknown or duplicate option; use --help"),
        };
        if slot.is_some() {
            return Err("duplicate option; use --help");
        }
        *slot = Some(args.next().ok_or("missing option value; use --help")?);
    }
    if !stdin {
        return Err("--passphrase-stdin is required; use --help");
    }
    Ok(Args {
        manifest: manifest.ok_or("--manifest is required")?.into(),
        fragments: fragments.ok_or("--fragments is required")?.into(),
        file_id: file_id
            .ok_or("--file-id is required")?
            .into_string()
            .map_err(|_| "invalid file ID")?,
        output: output.ok_or("--output is required")?.into(),
    })
}

fn read_passphrase(reader: impl Read) -> Result<Zeroizing<Vec<u8>>, &'static str> {
    let mut bytes = Zeroizing::new(Vec::new());
    reader
        .take((MAX_PASSPHRASE_BYTES + 3) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "could not read passphrase from stdin")?;
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
        if bytes.last() == Some(&b'\r') {
            bytes.pop();
        }
    }
    if bytes.is_empty()
        || bytes.len() > MAX_PASSPHRASE_BYTES
        || std::str::from_utf8(&bytes).is_err()
    {
        return Err("passphrase must be nonempty UTF-8 and at most 4096 bytes");
    }
    Ok(bytes)
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && args[0] == "--help" {
        println!("{USAGE}");
        return Ok(());
    }
    let args = parse(args)?;
    let passphrase = read_passphrase(std::io::stdin().lock())?;
    let report = recover(
        &args.manifest,
        &args.fragments,
        &args.file_id,
        &passphrase,
        &args.output,
    )
    .map_err(|e| e.to_string())?;
    println!("Recovered {} bytes in {} chunks; size and SHA-256 verified. Existing inputs were not changed.", report.bytes, report.chunks);
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Recovery failed: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stdin_is_bounded_and_only_removes_one_line_ending() {
        assert_eq!(
            &*read_passphrase(&b" spaced secret \r\n"[..]).unwrap(),
            b" spaced secret "
        );
        assert_eq!(&*read_passphrase(&b"secret\n\n"[..]).unwrap(), b"secret\n");
        assert!(read_passphrase(&b"\n"[..]).is_err());
        assert!(read_passphrase(&b"\xff"[..]).is_err());
        assert!(read_passphrase(std::io::repeat(b'x')).is_err());
        assert_eq!(
            read_passphrase(&vec![b'x'; MAX_PASSPHRASE_BYTES][..])
                .unwrap()
                .len(),
            MAX_PASSPHRASE_BYTES
        );
    }

    #[test]
    fn no_secret_flag_or_default_paths() {
        assert!(parse(Vec::<OsString>::new()).is_err());
        assert!(parse(["--passphrase", "secret"].map(OsString::from)).is_err());
        assert!(parse(["--manifest", "one", "--manifest", "two"].map(OsString::from)).is_err());
    }
}
