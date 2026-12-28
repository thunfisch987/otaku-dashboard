use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::core::{CoreError, CoreResult};

/// Writes a UTF-8 CSV with BOM to the user's Downloads folder (or home directory
/// when Downloads is unavailable) and returns the absolute path for the toast.
/// Existing exports are never overwritten: a numeric suffix is added before the
/// extension when the target filename is already taken.
pub fn write_csv(filename: &str, csv: &str) -> CoreResult<PathBuf> {
    let safe_name: String = filename
        .chars()
        .map(|c| {
            if c == '/' || c == '\\' || c == ':' {
                '-'
            } else {
                c
            }
        })
        .collect();
    let dir = dirs::download_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&dir)
        .map_err(|e| CoreError::unconfirmed(format!("Could not create export folder: {e}")))?;
    write_csv_in_dir(&dir, &safe_name, csv)
}

fn write_csv_in_dir(dir: &Path, filename: &str, csv: &str) -> CoreResult<PathBuf> {
    let mut bytes = Vec::with_capacity(csv.len() + 3);
    bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    bytes.extend_from_slice(csv.as_bytes());
    for index in 1..=9999 {
        let name = if index == 1 {
            filename.to_string()
        } else {
            filename_with_suffix(filename, index)
        };
        let path = dir.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                if let Err(error) = file.write_all(&bytes).and_then(|_| file.flush()) {
                    drop(file);
                    let _ = fs::remove_file(&path);
                    return Err(CoreError::unconfirmed(format!(
                        "Could not write {}: {error}",
                        path.display()
                    )));
                }
                return Ok(path);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(CoreError::unconfirmed(format!(
                    "Could not write {}: {error}",
                    path.display()
                )));
            }
        }
    }
    Err(CoreError::unconfirmed(format!(
        "Could not find an unused filename for {filename}."
    )))
}

fn filename_with_suffix(filename: &str, index: u32) -> String {
    let path = Path::new(filename);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(filename);
    match path.extension().and_then(|s| s.to_str()) {
        Some(ext) => format!("{stem}-{index}.{ext}"),
        None => format!("{filename}-{index}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_dir(name: &str) -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "otaku-export-test-{}-{}-{}",
            name,
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn writes_bom_prefixed_csv_to_requested_filename() {
        let dir = temp_dir("base");
        let path = write_csv_in_dir(&dir, "sales-2026-12-27.csv", "a,b").expect("write");
        assert_eq!(path, dir.join("sales-2026-12-27.csv"));
        assert_eq!(
            fs::read(&path).expect("read"),
            [0xEF, 0xBB, 0xBF, b'a', b',', b'b']
        );
        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn existing_exports_are_preserved_with_suffixes() {
        let dir = temp_dir("collision");
        let first = write_csv_in_dir(&dir, "stock-2026-12-27.csv", "first").expect("first");
        let second = write_csv_in_dir(&dir, "stock-2026-12-27.csv", "second").expect("second");
        let third = write_csv_in_dir(&dir, "stock-2026-12-27.csv", "third").expect("third");
        assert_eq!(first, dir.join("stock-2026-12-27.csv"));
        assert_eq!(second, dir.join("stock-2026-12-27-2.csv"));
        assert_eq!(third, dir.join("stock-2026-12-27-3.csv"));
        assert_eq!(
            fs::read_to_string(&first).expect("read first"),
            "\u{FEFF}first"
        );
        assert_eq!(
            fs::read_to_string(&second).expect("read second"),
            "\u{FEFF}second"
        );
        assert_eq!(
            fs::read_to_string(&third).expect("read third"),
            "\u{FEFF}third"
        );
        fs::remove_dir_all(&dir).expect("cleanup");
    }
}
