use anyhow::Result;
use console::{Key, Term};

pub fn prompt_masked_passphrase(prompt: &str) -> Result<String> {
    let term = Term::stderr();
    term.write_str(&format!("{prompt}: "))?;
    term.flush()?;

    let mut passphrase = String::new();
    loop {
        match term.read_key()? {
            Key::Char(ch) => {
                passphrase.push(ch);
                term.write_str("*")?;
                term.flush()?;
            }
            Key::Backspace if passphrase.pop().is_some() => {
                term.clear_chars(1)?;
                term.flush()?;
            }
            Key::Enter => {
                term.write_line("")?;
                break;
            }
            Key::CtrlC => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Interrupted,
                    "passphrase entry interrupted",
                )
                .into());
            }
            _ => {}
        }
    }

    Ok(passphrase)
}
