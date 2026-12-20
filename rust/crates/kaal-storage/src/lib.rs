//! SQLite persistence for KAAL: migrations, repositories and backups.
//!
//! All state lives in a single local database file. Credentials never do —
//! only credential *keys* are stored here.

pub mod db;
pub mod repos;

pub use db::Database;
