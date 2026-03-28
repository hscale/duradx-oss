// Observability — workflow event log types and re-exports.
//
// The actual DB query implementations live in `crate::db::queries::events`.
// This module re-exports the key types for convenient access from the
// `observability` namespace.

pub use crate::db::queries::events::{
    ListEventsInput, RecordEventInput, WorkflowEvent,
};
