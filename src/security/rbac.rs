//! RBAC (Role-Based Access Control) query operations for workflow permissions.
//!
//! Operates on the `workflow_permissions` table created in migration 14.

use crate::db::SystemDatabase;
use crate::error::Result;
use serde::{Deserialize, Serialize};
use sqlx::Row;

/// A workflow permission record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Permission {
    pub workflow_name: String,
    pub principal: String,
    pub permission: String,
    pub created_at: i64,
}

/// Input for setting (upserting) a workflow permission.
#[derive(Debug, Clone)]
pub struct SetPermissionInput {
    pub workflow_name: String,
    pub principal: String,
    pub permission: String,
}

/// Input for deleting a workflow permission.
#[derive(Debug, Clone)]
pub struct DeletePermissionInput {
    pub workflow_name: String,
    pub principal: String,
    pub permission: String,
}

impl SystemDatabase {
    /// UPSERT a permission into workflow_permissions.
    ///
    /// If the (workflow_name, principal, permission) tuple already exists,
    /// this is a no-op (ON CONFLICT DO NOTHING).
    pub async fn set_permission(&self, input: &SetPermissionInput) -> Result<()> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"INSERT INTO {schema}.workflow_permissions
                (workflow_name, principal, permission)
                VALUES ($1, $2, $3)
                ON CONFLICT (workflow_name, principal, permission) DO NOTHING"#
        );

        sqlx::query(&query)
            .bind(&input.workflow_name)
            .bind(&input.principal)
            .bind(&input.permission)
            .execute(self.pg())
            .await?;

        Ok(())
    }

    /// Check whether a specific permission exists for a principal on a workflow.
    pub async fn check_permission(
        &self,
        workflow_name: &str,
        principal: &str,
        permission: &str,
    ) -> Result<bool> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"SELECT EXISTS(
                SELECT 1 FROM {schema}.workflow_permissions
                WHERE workflow_name = $1 AND principal = $2 AND permission = $3
            ) AS has_permission"#
        );

        let row = sqlx::query(&query)
            .bind(workflow_name)
            .bind(principal)
            .bind(permission)
            .fetch_one(self.pg())
            .await?;

        let exists: bool = row.get("has_permission");
        Ok(exists)
    }

    /// List all permissions for a given workflow.
    pub async fn list_permissions(&self, workflow_name: &str) -> Result<Vec<Permission>> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"SELECT workflow_name, principal, permission, created_at
               FROM {schema}.workflow_permissions
               WHERE workflow_name = $1
               ORDER BY principal, permission"#
        );

        let rows = sqlx::query(&query)
            .bind(workflow_name)
            .fetch_all(self.pg())
            .await?;

        let permissions = rows
            .iter()
            .map(|row| Permission {
                workflow_name: row.get("workflow_name"),
                principal: row.get("principal"),
                permission: row.get("permission"),
                created_at: row.get("created_at"),
            })
            .collect();

        Ok(permissions)
    }

    /// Delete a specific permission.
    pub async fn delete_permission(&self, input: &DeletePermissionInput) -> Result<()> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"DELETE FROM {schema}.workflow_permissions
               WHERE workflow_name = $1 AND principal = $2 AND permission = $3"#
        );

        sqlx::query(&query)
            .bind(&input.workflow_name)
            .bind(&input.principal)
            .bind(&input.permission)
            .execute(self.pg())
            .await?;

        Ok(())
    }
}
