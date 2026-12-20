use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct StoredSession {
    cookie: String,
}

/// Persists the Better Auth session cookie in the per-user config directory.
/// On Unix the file is created with 0600 permissions inside a 0700 directory.
pub fn save_cookie(path: &Path, cookie: &str) -> Result<(), String> {
    let Some(parent) = path.parent() else {
        return Err("Session path has no parent directory.".to_string());
    };
    let parent_existed = parent.exists();
    fs::create_dir_all(parent).map_err(|e| format!("Could not create config directory: {e}"))?;
    #[cfg(unix)]
    if !parent_existed {
        // Only tighten a directory we just created; the user may have chosen
        // an existing OTAKU_CONFIG_DIR with its own permissions.
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
    }
    let data = serde_json::to_vec(&StoredSession {
        cookie: cookie.to_string(),
    })
    .map_err(|e| format!("Could not encode session: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    {
        use std::io::Write;
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&tmp)
            .map_err(|e| format!("Could not write session file: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // `mode` only applies when creating a new file; also cover a stale
            // temp file left by an earlier failed save.
            fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))
                .map_err(|e| format!("Could not secure session file: {e}"))?;
        }
        file.write_all(&data)
            .map_err(|e| format!("Could not write session file: {e}"))?;
    }
    fs::rename(&tmp, path).map_err(|e| format!("Could not save session file: {e}"))?;
    Ok(())
}

pub fn load_cookie(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let stored: StoredSession = serde_json::from_slice(&bytes).ok()?;
    let cookie = stored.cookie.trim().to_string();
    if cookie.is_empty() {
        None
    } else {
        Some(cookie)
    }
}

pub fn clear_cookie(path: &Path) {
    let _ = fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_cookie_roundtrip_and_clear() {
        let dir = std::env::temp_dir().join(format!("otaku-session-test-{}", uuid::Uuid::new_v4()));
        let path = dir.join("session.json");
        assert!(load_cookie(&path).is_none());
        save_cookie(&path, "better-auth.session_token=abc").unwrap();
        assert_eq!(
            load_cookie(&path).as_deref(),
            Some("better-auth.session_token=abc")
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        clear_cookie(&path);
        assert!(load_cookie(&path).is_none());
        let _ = fs::remove_dir_all(dir);
    }
}
