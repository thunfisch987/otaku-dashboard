use std::env;
use std::fmt;
use std::path::{Path, PathBuf};

/// Env file names the app accepts, in precedence order within one directory.
pub const ENV_FILE_NAMES: [&str; 3] = [".env", ".env.local", "otaku-dashboard.env"];

/// Resolved per-user config directory override or OS config dir, if available.
pub fn env_config_dir() -> Option<PathBuf> {
    if let Some(dir) = env::var("OTAKU_CONFIG_DIR")
        .ok()
        .filter(|v| !v.trim().is_empty())
    {
        return Some(PathBuf::from(dir));
    }
    dirs::config_dir().map(|dir| dir.join("otaku-dashboard"))
}

/// Per-user config directory, also used for the saved session and installed env file.
pub fn default_config_dir() -> PathBuf {
    env_config_dir().unwrap_or_else(|| PathBuf::from(".otaku-dashboard"))
}

/// Directories searched for a runtime env file, in precedence order:
/// the per-user config directory when available, then the executable directory
/// and up to two parents (for portable layout next to the binary). Debug builds
/// also check the current working directory first for a development checkout.
pub fn env_search_dirs(
    config_dir: Option<&Path>,
    exe: Option<&Path>,
    include_cwd: bool,
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if include_cwd {
        dirs.push(PathBuf::from("."));
    }
    if let Some(config_dir) = config_dir {
        dirs.push(config_dir.to_path_buf());
    }
    if let Some(mut dir) = exe.and_then(Path::parent).map(Path::to_path_buf) {
        for _ in 0..3 {
            dirs.push(dir.clone());
            let Some(parent) = dir.parent() else { break };
            dir = parent.to_path_buf();
        }
    }
    dirs
}

#[derive(Clone)]
pub struct Config {
    /// Convex deployment URL, without trailing slash.
    pub convex_url: String,
    /// Convex HTTP site URL, for Better Auth endpoints.
    pub convex_site_url: String,
    /// Origin sent on server-side Better Auth calls; must be a trusted origin.
    pub auth_origin: String,
    /// Loopback URL the native Google sign-in flow listens on for the OTT callback.
    pub native_auth_callback_url: String,
    /// Base URL used when copying a form's public preorder link.
    pub preorder_public_url: String,
    pub dev_tools_enabled: bool,
    pub dev_auth_email: Option<String>,
    pub dev_auth_password: Option<String>,
    pub config_dir: PathBuf,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let convex_url = required_url("CONVEX_URL")?;
        let convex_site_url = required_url("CONVEX_SITE_URL")?;

        let site_url = env::var("SITE_URL")
            .ok()
            .or_else(|| env::var("NUXT_PUBLIC_SITE_URL").ok())
            .filter(|v| !v.trim().is_empty());

        let auth_origin = match env::var("AUTH_ORIGIN")
            .ok()
            .filter(|v| !v.trim().is_empty())
        {
            Some(value) => normalize_origin(&value).map_err(|e| format!("AUTH_ORIGIN: {e}"))?,
            None => match &site_url {
                Some(value) => normalize_origin(value).map_err(|e| format!("SITE_URL: {e}"))?,
                None => "http://localhost:3001".to_string(),
            },
        };

        let native_auth_callback_url = validate_callback_url(
            env::var("NATIVE_AUTH_CALLBACK_URL")
                .ok()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| "http://localhost:3000/native/callback".to_string())
                .as_str(),
        )
        .map_err(|e| format!("NATIVE_AUTH_CALLBACK_URL: {e}"))?;

        let preorder_public_url = match env::var("PREORDER_PUBLIC_URL")
            .ok()
            .or_else(|| env::var("PUBLIC_PREORDER_BASE_URL").ok())
            .filter(|v| !v.trim().is_empty())
        {
            Some(value) => {
                normalize_origin(&value).map_err(|e| format!("PREORDER_PUBLIC_URL: {e}"))?
            }
            None => match &site_url {
                Some(value) => normalize_origin(value).map_err(|e| format!("SITE_URL: {e}"))?,
                None => "http://localhost:3001".to_string(),
            },
        };

        let config_dir = default_config_dir();

        Ok(Self {
            convex_url,
            convex_site_url,
            auth_origin,
            native_auth_callback_url,
            preorder_public_url,
            dev_tools_enabled: env::var("ENABLE_DEV_TOOLS")
                .map(|v| v.eq_ignore_ascii_case("true"))
                .unwrap_or(false),
            dev_auth_email: env::var("DEV_AUTH_EMAIL")
                .ok()
                .filter(|v| !v.trim().is_empty()),
            dev_auth_password: env::var("DEV_AUTH_PASSWORD").ok().filter(|v| !v.is_empty()),
            config_dir,
        })
    }

    pub fn session_file(&self) -> PathBuf {
        self.config_dir.join("session.json")
    }

    pub fn dev_login_available(&self) -> bool {
        self.dev_tools_enabled
            && self.dev_auth_email.is_some()
            && self.dev_auth_password.is_some()
            && !is_production_host(&self.auth_origin)
    }

    pub fn dev_email(&self) -> Option<&str> {
        self.dev_auth_email.as_deref()
    }

    /// Host-only display for the login/settings screen; never includes credentials.
    pub fn convex_host(&self) -> String {
        url::Url::parse(&self.convex_url)
            .ok()
            .and_then(|u| u.host_str().map(|h| h.to_string()))
            .unwrap_or_else(|| self.convex_url.clone())
    }

    pub fn google_callback_host(&self) -> String {
        url::Url::parse(&self.native_auth_callback_url)
            .ok()
            .map(|u| {
                let host = u.host_str().unwrap_or("localhost");
                match u.port() {
                    Some(port) => {
                        format!("{}://{}:{}{}", u.scheme(), host, port, u.path())
                    }
                    None => format!("{}://{}{}", u.scheme(), host, u.path()),
                }
            })
            .unwrap_or_else(|| self.native_auth_callback_url.clone())
    }
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("convex_url", &self.convex_url)
            .field("convex_site_url", &self.convex_site_url)
            .field("auth_origin", &self.auth_origin)
            .field("native_auth_callback_url", &self.native_auth_callback_url)
            .field("preorder_public_url", &self.preorder_public_url)
            .field("dev_tools_enabled", &self.dev_tools_enabled)
            .field("dev_auth_email", &self.dev_auth_email)
            .field(
                "dev_auth_password",
                &self.dev_auth_password.as_ref().map(|_| "<redacted>"),
            )
            .field("config_dir", &self.config_dir)
            .finish()
    }
}

fn required_url(key: &str) -> Result<String, String> {
    let raw = env::var(key).map_err(|_| format!("{key} is not set"))?;
    normalize_origin(&raw).map_err(|e| format!("{key}: {e}"))
}

fn is_loopback_host(host: &str) -> bool {
    let host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    matches!(host.as_str(), "localhost" | "127.0.0.1" | "::1")
}

fn is_production_host(origin: &str) -> bool {
    let Ok(parsed) = url::Url::parse(origin) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    host == "lilbitgay.de" || host.ends_with(".lilbitgay.de")
}

pub fn normalize_origin(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    let parsed = url::Url::parse(trimmed).map_err(|e| format!("invalid URL: {e}"))?;
    let Some(host) = parsed.host_str() else {
        return Err("URL has no host".to_string());
    };
    match parsed.scheme() {
        "http" => {
            if !is_loopback_host(host) {
                return Err(
                    "http is only allowed for loopback hosts (localhost, 127.0.0.1, [::1]); use https for remote hosts"
                        .to_string(),
                );
            }
        }
        "https" => {}
        other => return Err(format!("unsupported URL scheme: {other}")),
    }
    if parsed.username() != "" || parsed.password().is_some() {
        return Err("URL must not contain credentials".to_string());
    }
    Ok(trimmed.to_string())
}

/// Validates the local callback the native Google sign-in flow listens on.
/// It must be plain HTTP on a loopback host (the listener is not a TLS server),
/// with no query or fragment.
pub fn validate_callback_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let parsed = url::Url::parse(trimmed).map_err(|e| format!("invalid URL: {e}"))?;
    if parsed.scheme() != "http" {
        return Err("callback URL must use http on a loopback host".to_string());
    }
    let Some(host) = parsed.host_str() else {
        return Err("callback URL has no host".to_string());
    };
    if !is_loopback_host(host) {
        return Err(
            "callback URL host must be localhost, 127.0.0.1, or [::1] (loopback only)".to_string(),
        );
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err("callback URL must not contain a query or fragment".to_string());
    }
    Ok(trimmed.trim_end_matches('/').to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_trailing_slashes() {
        assert_eq!(
            normalize_origin("http://localhost:3000/").unwrap(),
            "http://localhost:3000"
        );
        assert_eq!(
            validate_callback_url("http://localhost:3000/native/callback/").unwrap(),
            "http://localhost:3000/native/callback"
        );
        assert_eq!(
            validate_callback_url("http://127.0.0.1:3000/cb").unwrap(),
            "http://127.0.0.1:3000/cb"
        );
        assert_eq!(
            validate_callback_url("http://[::1]:3000/cb").unwrap(),
            "http://[::1]:3000/cb"
        );
    }

    #[test]
    fn rejects_non_http_schemes_and_bad_callbacks() {
        assert!(normalize_origin("ftp://example.test").is_err());
        assert!(validate_callback_url("http://localhost:3000/cb?x=1").is_err());
        assert!(validate_callback_url("http://192.168.1.10:3000/cb").is_err());
        assert!(validate_callback_url("http://example.test/cb").is_err());
        assert!(validate_callback_url("https://localhost:3000/cb").is_err());
        assert!(validate_callback_url("http://localhost:3000/cb#frag").is_err());
    }

    #[test]
    fn remote_hosts_require_https() {
        assert!(normalize_origin("http://example.test").is_err());
        assert!(normalize_origin("http://192.168.1.10:8080").is_err());
        assert_eq!(
            normalize_origin("https://example.test/").unwrap(),
            "https://example.test"
        );
        assert!(normalize_origin("https://user:pass@example.test").is_err());
    }

    #[test]
    fn production_gate_matches_exact_host_and_subdomains() {
        assert!(is_production_host("https://www.lilbitgay.de"));
        assert!(is_production_host("https://lilbitgay.de"));
        assert!(!is_production_host("https://notlilbitgay.de"));
        assert!(!is_production_host("http://localhost:3001"));
    }

    #[test]
    fn env_search_prefers_config_dir_then_exe_ancestors_and_optional_cwd() {
        let config = PathBuf::from("operator-config/otaku-dashboard");
        let exe = PathBuf::from("opt/otaku/usr/bin/otaku-dashboard");

        let release_dirs = env_search_dirs(Some(&config), Some(&exe), false);
        assert_eq!(release_dirs[0], config);
        assert_eq!(release_dirs[1], PathBuf::from("opt/otaku/usr/bin"));
        assert_eq!(release_dirs[2], PathBuf::from("opt/otaku/usr"));
        assert_eq!(release_dirs[3], PathBuf::from("opt/otaku"));
        assert_eq!(release_dirs.len(), 4);

        let debug_dirs = env_search_dirs(Some(&config), Some(&exe), true);
        assert_eq!(debug_dirs[0], PathBuf::from("."));
        assert_eq!(&debug_dirs[1..], release_dirs.as_slice());

        let no_config_dirs = env_search_dirs(None, Some(&exe), false);
        assert_eq!(no_config_dirs, release_dirs[1..].to_vec());
    }

    #[test]
    fn callback_display_includes_port_and_path() {
        let config_for = |callback: &str| Config {
            convex_url: "https://example.test".to_string(),
            convex_site_url: "https://example.test".to_string(),
            auth_origin: "http://localhost:3001".to_string(),
            native_auth_callback_url: callback.to_string(),
            preorder_public_url: "http://localhost:3001".to_string(),
            dev_tools_enabled: false,
            dev_auth_email: None,
            dev_auth_password: None,
            config_dir: PathBuf::from("/tmp/otaku-config"),
        };
        assert_eq!(
            config_for("http://localhost:3000/native/callback").google_callback_host(),
            "http://localhost:3000/native/callback"
        );
        assert_eq!(
            config_for("http://[::1]:3000/native/callback").google_callback_host(),
            "http://[::1]:3000/native/callback"
        );
    }

    #[test]
    fn debug_output_redacts_dev_password() {
        let config = Config {
            convex_url: "https://example.test".to_string(),
            convex_site_url: "https://example.test".to_string(),
            auth_origin: "http://localhost:3001".to_string(),
            native_auth_callback_url: "http://localhost:3000/native/callback".to_string(),
            preorder_public_url: "http://localhost:3001".to_string(),
            dev_tools_enabled: true,
            dev_auth_email: Some("dev@example.test".to_string()),
            dev_auth_password: Some("super-secret-password".to_string()),
            config_dir: PathBuf::from("/tmp/otaku-config"),
        };
        let rendered = format!("{config:?}");
        assert!(!rendered.contains("super-secret-password"));
        assert!(rendered.contains("<redacted>"));
    }
}
