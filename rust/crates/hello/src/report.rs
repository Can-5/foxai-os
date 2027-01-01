//! Puts the report about problems into the user's documents and opens it. It
//! is sent nowhere: whoever wants help reads it first and shares it then.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use foxai_update_core::system::run;
use foxai_update_core::trouble;

pub fn write() -> Result<String> {
    let text = trouble::text()?;
    let folder = PathBuf::from(run("xdg-user-dir", &["DOCUMENTS"])?.trim());
    let file = place(&folder, &text)?;
    // The file is there either way.
    let _ = run("xdg-open", &[file.to_str().context("Klasörün adı okunamıyor")?]);
    Ok(format!("Rapor kaydedildi: {}", file.display()))
}

/// Never over a report that is there.
fn place(folder: &Path, text: &str) -> Result<PathBuf> {
    for n in 1..1000 {
        let end = if n == 1 { String::new() } else { format!(" {n}") };
        let file = folder.join(format!("FoxAI sorun raporu{end}.txt"));
        match OpenOptions::new().write(true).create_new(true).open(&file) {
            Ok(mut f) => {
                f.write_all(text.as_bytes())?;
                return Ok(file);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e).with_context(|| format!("{} yazılamadı", file.display())),
        }
    }
    bail!("Klasörde çok fazla rapor var")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_older_report_stays() {
        let folder = std::env::temp_dir().join(format!("foxai-rapor-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (a, b) = (place(&folder, "bir").unwrap(), place(&folder, "iki").unwrap());
        let read = |p: &Path| std::fs::read_to_string(p).unwrap();
        let (one, two) = (read(&a), read(&b));
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!((one.as_str(), two.as_str()), ("bir", "iki"));
        assert!(b.ends_with("FoxAI sorun raporu 2.txt"));
    }
}
