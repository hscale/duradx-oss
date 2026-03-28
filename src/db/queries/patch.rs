// Patch DB query operations.
//
// Ported from Go system_database.go patching section.
// Patches allow replacing a step in an existing workflow with a new
// implementation. The patch marker is stored in operation_outputs so
// that on replay the engine knows which code path to take.

use crate::db::SystemDatabase;
use crate::error::Result;
use sqlx::Row;

// ---------------------------------------------------------------------------
// Input structs
// ---------------------------------------------------------------------------

pub struct PatchInput {
    pub workflow_id: String,
    pub step_id: i32,
    pub patch_name: String,
}

/// Result of checking whether a patch exists at a given step.
pub enum PatchCheckResult {
    /// No operation recorded at this step yet (new workflow or step not reached).
    NotFound,
    /// A matching patch marker was found (patched workflow being re-executed).
    Matches,
    /// A different function name was recorded (original workflow before patch).
    Mismatched { recorded_name: String },
}

// ---------------------------------------------------------------------------
// impl SystemDatabase — patch queries
// ---------------------------------------------------------------------------

impl SystemDatabase {
    /// Check whether an operation output already exists for the given
    /// workflow/step and return its function_name.
    ///
    /// This is used to determine if a patch marker was previously inserted
    /// or if the step was recorded under a different (original) function name.
    pub async fn does_patch_exist(
        &self,
        input: &PatchInput,
    ) -> Result<PatchCheckResult> {
        let schema = self.sanitized_schema();
        let query = format!(
            "SELECT function_name FROM {schema}.operation_outputs \
             WHERE workflow_uuid = $1 AND function_id = $2"
        );

        let row = sqlx::query(&query)
            .bind(&input.workflow_id)
            .bind(input.step_id)
            .fetch_optional(self.pg())
            .await?;

        match row {
            Some(row) => {
                let recorded_name: String = row.get("function_name");
                if recorded_name == input.patch_name {
                    Ok(PatchCheckResult::Matches)
                } else {
                    Ok(PatchCheckResult::Mismatched { recorded_name })
                }
            }
            None => Ok(PatchCheckResult::NotFound),
        }
    }

    /// Insert a patch marker into operation_outputs.
    ///
    /// Called when `does_patch_exist` returns `NotFound` — the workflow is new
    /// or has not yet reached this step, so we claim it for the patched code path.
    pub async fn insert_patch_marker(
        &self,
        input: &PatchInput,
    ) -> Result<()> {
        let schema = self.sanitized_schema();
        let query = format!(
            "INSERT INTO {schema}.operation_outputs \
             (workflow_uuid, function_id, function_name) \
             VALUES ($1, $2, $3)"
        );

        sqlx::query(&query)
            .bind(&input.workflow_id)
            .bind(input.step_id)
            .bind(&input.patch_name)
            .execute(self.pg())
            .await?;

        Ok(())
    }

    /// Combined check-and-insert for patches.
    ///
    /// Returns `true` if the patched code path should run:
    /// - Step not yet recorded -> inserts marker, returns `true`
    /// - Step recorded with same patch name -> returns `true` (re-execution)
    /// - Step recorded with different name -> returns `false` (original workflow)
    pub async fn patch(
        &self,
        input: &PatchInput,
    ) -> Result<bool> {
        match self.does_patch_exist(input).await? {
            PatchCheckResult::NotFound => {
                self.insert_patch_marker(input).await?;
                Ok(true)
            }
            PatchCheckResult::Matches => Ok(true),
            PatchCheckResult::Mismatched { .. } => Ok(false),
        }
    }
}