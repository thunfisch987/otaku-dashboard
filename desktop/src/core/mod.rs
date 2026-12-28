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

#[cfg(test)]
mod tests {
    use super::*;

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
