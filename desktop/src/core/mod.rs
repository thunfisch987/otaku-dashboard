pub mod cart;
pub mod config;
pub mod convex;
pub mod export;
pub mod format;
pub mod models;
pub mod pricing;
pub mod session_store;

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorKind {
    /// The server definitively rejected the operation; nothing was written.
    Rejected,
    /// Validation or preflight rejected the request before it was sent, so a
    /// server-side idempotency check has not run for this attempt.
    Precondition,
    /// Network/transport/unexpected server failure; outcome may be unknown.
    Unconfirmed,
    /// The session is missing, expired, or the account is not allowed.
    Auth,
}

#[derive(Debug, Clone)]
pub struct CoreError {
    pub kind: ErrorKind,
    pub message: String,
}

impl CoreError {
    pub fn rejected(message: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::Rejected,
            message: message.into(),
        }
    }
    pub fn precondition(message: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::Precondition,
            message: message.into(),
        }
    }
    pub fn unconfirmed(message: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::Unconfirmed,
            message: message.into(),
        }
    }
    pub fn auth(message: impl Into<String>) -> Self {
        Self {
            kind: ErrorKind::Auth,
            message: message.into(),
        }
    }
    /// Mark failures before the checkout mutation as preconditions so they
    /// are reported as not committed without resolving an earlier unconfirmed
    /// attempt; auth failures keep their kind.
    pub fn into_precondition(self) -> Self {
        match self.kind {
            ErrorKind::Rejected | ErrorKind::Unconfirmed => Self::precondition(self.message),
            _ => self,
        }
    }
    pub fn is_auth(&self) -> bool {
        self.kind == ErrorKind::Auth
    }
    pub fn is_rejected(&self) -> bool {
        matches!(self.kind, ErrorKind::Rejected | ErrorKind::Precondition)
    }
    pub fn is_definitive_rejection(&self) -> bool {
        self.kind == ErrorKind::Rejected
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CoreError {}

pub type CoreResult<T> = Result<T, CoreError>;

/// In-memory idempotency token for a create attempt. Kept across unconfirmed
/// failures, dialog closes, and session resets until the attempt is confirmed
/// or definitively rejected, so retrying the same create cannot duplicate rows.
#[derive(Default, Debug)]
pub struct CreateToken {
    pending: Option<String>,
}

impl CreateToken {
    pub fn current(&mut self) -> String {
        self.pending
            .get_or_insert_with(|| uuid::Uuid::new_v4().to_string())
            .clone()
    }

    pub fn clear(&mut self) {
        self.pending = None;
    }

    /// Resolves an error from a create attempt. Definitive rejections replace
    /// the token and return the replacement so an open dialog stays in sync
    /// with AppRoot; unconfirmed and preflight errors keep the current token.
    pub fn resolve_error(&mut self, error: &CoreError) -> Option<String> {
        if error.is_definitive_rejection() {
            self.clear();
            Some(self.current())
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_token_is_reused_until_cleared() {
        let mut token = CreateToken::default();
        let first = token.current();
        assert_eq!(first, token.current());
        token.clear();
        let next = token.current();
        assert_ne!(first, next);
    }

    #[test]
    fn create_token_survives_unconfirmed_errors_and_clears_on_rejection() {
        let mut token = CreateToken::default();
        let mut dialog_token = token.current();
        assert_eq!(
            dialog_token,
            token.current(),
            "initial dialog token matches AppRoot"
        );
        assert!(
            token
                .resolve_error(&CoreError::unconfirmed("offline"))
                .is_none()
        );
        assert_eq!(dialog_token, token.current());
        assert!(
            token
                .resolve_error(&CoreError::precondition("preflight"))
                .is_none()
        );
        assert_eq!(dialog_token, token.current());

        let first = dialog_token;
        let replacement = token
            .resolve_error(&CoreError::rejected("validation failed"))
            .expect("definitive rejection rotates the token");
        dialog_token = replacement;
        assert_eq!(dialog_token, token.current());
        assert_ne!(dialog_token, first);
        assert!(
            token
                .resolve_error(&CoreError::unconfirmed("offline"))
                .is_none()
        );
        assert_eq!(dialog_token, token.current());
    }

    #[test]
    fn checkout_preflight_failures_do_not_resolve_unconfirmed_attempts() {
        let rejected = CoreError::rejected("price mismatch").into_precondition();
        assert!(rejected.is_rejected());
        assert!(!rejected.is_definitive_rejection());

        let network = CoreError::unconfirmed("offline").into_precondition();
        assert!(network.is_rejected());
        assert!(!network.is_definitive_rejection());

        let auth = CoreError::auth("expired").into_precondition();
        assert!(auth.is_auth());
        assert!(!auth.is_rejected());

        let server = CoreError::rejected("server refused the sale");
        assert!(server.is_rejected());
        assert!(server.is_definitive_rejection());
    }
}
