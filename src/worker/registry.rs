// Worker registry module.
//
// Re-exports the DB query types for convenience. The actual SQL
// operations live in `db::queries::worker` on `impl SystemDatabase`.

pub use crate::db::queries::worker::{RegisterWorkerInput, WorkerInfo};
