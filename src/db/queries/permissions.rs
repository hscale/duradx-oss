// Permission query operations are implemented in src/security/rbac.rs
// as methods on SystemDatabase. This module re-exports the types for
// convenience when importing from the db::queries path.

pub use crate::security::rbac::{
    DeletePermissionInput, Permission, SetPermissionInput,
};
