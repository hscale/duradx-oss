// Step lease module.
//
// Re-exports the DB query types for convenience. The actual SQL
// operations live in `db::queries::lease` on `impl SystemDatabase`.

pub use crate::db::queries::lease::AcquireLeaseInput;
