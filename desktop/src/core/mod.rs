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
    pub fn is_auth(&self) -> bool {
        self.kind == ErrorKind::Auth
    }
    pub fn is_rejected(&self) -> bool {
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
