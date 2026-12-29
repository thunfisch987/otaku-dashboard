#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "otaku-sync-env-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run_sync_env(src: &Path, dest: &Path) {
    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("scripts")
        .join("sync-env.sh");
    let output = Command::new("bash")
        .arg(script)
        .arg(src)
        .arg(dest)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "sync-env.sh failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

#[test]
fn replaces_permissive_destination_with_mode_600() {
    let dir = TempDir::new("mode");
    let src = dir.path().join("source.env");
    let dest = dir.path().join("dest.env");
    fs::write(
        &src,
        "CONVEX_URL=https://example.convex.cloud\nCONVEX_SITE_URL=https://example.convex.site\n",
    )
    .unwrap();
    fs::write(&dest, "old permissive file\n").unwrap();
    fs::set_permissions(&dest, fs::Permissions::from_mode(0o644)).unwrap();

    run_sync_env(&src, &dest);

    let mode = fs::metadata(&dest).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let contents = fs::read_to_string(&dest).unwrap();
    assert!(!contents.contains("old permissive file"));
    assert!(contents.contains("CONVEX_URL=https://example.convex.cloud\n"));
}

#[test]
fn strips_inline_comments_and_preserves_hashes_inside_values() {
    let dir = TempDir::new("comments");
    let src = dir.path().join("source.env");
    let dest = dir.path().join("dest.env");
    fs::write(
        &src,
        concat!(
            "CONVEX_URL=https://example.convex.cloud # inline comment\n",
            "CONVEX_SITE_URL=\"https://example.convex.site\" # quoted value comment\n",
            "ENABLE_DEV_TOOLS=true # dev tools\n",
            "DEV_AUTH_EMAIL= # disabled\n",
            "DEV_AUTH_PASSWORD=\"secret # hash\" # trailing comment\n",
            "SITE_URL=https://example.test # site comment\n",
        ),
    )
    .unwrap();

    run_sync_env(&src, &dest);

    let contents = fs::read_to_string(&dest).unwrap();
    assert!(contents.contains("\nCONVEX_URL=https://example.convex.cloud\n"));
    assert!(contents.contains("\nCONVEX_SITE_URL=https://example.convex.site\n"));
    assert!(contents.contains("\nAUTH_ORIGIN=https://example.test\n"));
    assert!(contents.contains("\nENABLE_DEV_TOOLS=true\n"));
    assert!(contents.contains("\nDEV_AUTH_PASSWORD=\"secret # hash\"\n"));
    assert!(!contents.contains("DEV_AUTH_EMAIL="));
    assert!(!contents.contains("# inline comment"));
    assert!(!contents.contains("# dev tools"));
    assert!(!contents.contains("# trailing comment"));
}

#[test]
fn decodes_escaped_characters_in_quoted_values() {
    let dir = TempDir::new("escapes");
    let src = dir.path().join("source.env");
    let dest = dir.path().join("dest.env");
    fs::write(
        &src,
        concat!(
            "CONVEX_URL=https://example.convex.cloud\n",
            "CONVEX_SITE_URL=https://example.convex.site\n",
            "DEV_AUTH_PASSWORD=\"pa\\\"ss\\\\word\\$x\\nnext\"\n",
        ),
    )
    .unwrap();

    run_sync_env(&src, &dest);

    let values: std::collections::HashMap<_, _> = dotenvy::from_path_iter(&dest)
        .unwrap()
        .map(|item| item.unwrap())
        .collect();
    assert_eq!(
        values.get("DEV_AUTH_PASSWORD").map(String::as_str),
        Some("pa\"ss\\word$x\nnext")
    );
}

#[test]
fn preserves_unquoted_hash_without_preceding_whitespace() {
    let dir = TempDir::new("literal-hash");
    let src = dir.path().join("source.env");
    let dest = dir.path().join("dest.env");
    fs::write(
        &src,
        concat!(
            "CONVEX_URL=https://example.convex.cloud\n",
            "CONVEX_SITE_URL=https://example.convex.site\n",
            "DEV_AUTH_PASSWORD=secret#with#hash\n",
        ),
    )
    .unwrap();

    run_sync_env(&src, &dest);

    let contents = fs::read_to_string(&dest).unwrap();
    assert!(contents.contains("\nDEV_AUTH_PASSWORD=\"secret#with#hash\"\n"));
}
