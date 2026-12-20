use std::fs;
use std::path::PathBuf;

use crate::core::{CoreError, CoreResult};

/// Writes a UTF-8 CSV with BOM to the user's Downloads folder (or home directory
/// when Downloads is unavailable) and returns the absolute path for the toast.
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
    let path = dir.join(safe_name);
    let mut bytes = Vec::with_capacity(csv.len() + 3);
    bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    bytes.extend_from_slice(csv.as_bytes());
    fs::write(&path, bytes)
        .map_err(|e| CoreError::unconfirmed(format!("Could not write {}: {e}", path.display())))?;
    Ok(path)
}
