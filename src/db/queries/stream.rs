// Stream DB query operations.
//
// Ported from Go system_database.go stream section.
// These are the pure DB-level operations for workflow streams.
// Streams allow workflows to produce ordered sequences of values
// that can be read by consumers, with a sentinel value to mark closure.

use crate::db::SystemDatabase;
use crate::error::{DuradxError, Result};
use sqlx::{Executor, Postgres, Row, Transaction};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Sentinel value written to mark a stream as closed.
pub const DURADX_STREAM_CLOSED_SENTINEL: &str = "__DBOS_STREAM_CLOSED__";

// ---------------------------------------------------------------------------
// Input / Output structs
// ---------------------------------------------------------------------------

pub struct WriteStreamInput {
    pub workflow_id: String,
    pub key: String,
    pub value: Option<String>,
    pub function_id: i32,
}

pub struct ReadStreamInput {
    pub workflow_id: String,
    pub key: String,
    pub from_offset: i32,
}

pub struct StreamEntry {
    pub value: String,
    pub offset: i32,
}

pub struct ReadStreamResult {
    pub entries: Vec<StreamEntry>,
    pub closed: bool,
}

// ---------------------------------------------------------------------------
// impl SystemDatabase — stream queries
// ---------------------------------------------------------------------------

impl SystemDatabase {
    /// Write a value to a workflow stream.
    ///
    /// Checks if the stream is already closed (sentinel exists), gets the next
    /// offset, then inserts. Returns an error if the stream has been closed.
    pub async fn write_stream(
        &self,
        input: &WriteStreamInput,
    ) -> Result<()> {
        self.write_stream_impl(input, self.pg()).await
    }

    /// Write a value to a workflow stream within a transaction.
    pub async fn write_stream_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        input: &WriteStreamInput,
    ) -> Result<()> {
        self.write_stream_impl(input, &mut **tx).await
    }

    async fn write_stream_impl<'e, E>(
        &self,
        input: &WriteStreamInput,
        executor: E,
    ) -> Result<()>
    where
        E: Executor<'e, Database = Postgres>,
    {
        let schema = self.sanitized_schema();

        // We need multiple queries on the same executor. Since sqlx's Executor
        // is consumed on use, we must use a concrete type. For the pool case
        // we begin our own tx; for the tx case the caller already has one.
        // To avoid duplicating logic, we'll inline the SQL into a single
        // DO block... but that's fragile. Instead, accept the limitation and
        // use a different approach: always run on a transaction.
        //
        // The public methods handle this: write_stream begins a tx,
        // write_stream_tx reuses the caller's tx.
        //
        // However, the generic E approach won't work for multiple queries.
        // We'll use a workaround: combine the check + get offset + insert
        // into a single SQL statement using a CTE.
        let query = format!(
            r#"WITH closed_check AS (
                SELECT 1 AS is_closed FROM {schema}.streams
                WHERE workflow_uuid = $1 AND key = $2 AND value = $3
                LIMIT 1
            ),
            next_offset AS (
                SELECT COALESCE(MAX("offset"), -1) + 1 AS next_off
                FROM {schema}.streams
                WHERE workflow_uuid = $1 AND key = $2
            )
            INSERT INTO {schema}.streams (workflow_uuid, key, value, "offset", function_id)
            SELECT $1, $2, $4, next_offset.next_off, $5
            FROM next_offset
            WHERE NOT EXISTS (SELECT 1 FROM closed_check)
            RETURNING "offset""#
        );

        let row = sqlx::query(&query)
            .bind(&input.workflow_id)
            .bind(&input.key)
            .bind(DURADX_STREAM_CLOSED_SENTINEL)
            .bind(&input.value)
            .bind(input.function_id)
            .fetch_optional(executor)
            .await?;

        if row.is_none() {
            return Err(DuradxError::Internal(format!(
                "stream '{}' is already closed",
                input.key
            )));
        }

        Ok(())
    }

    /// Read stream entries starting from a given offset.
    ///
    /// Returns the entries and whether the stream has been closed.
    /// Entries are ordered by offset ascending. The sentinel entry itself
    /// is not included in the returned entries.
    pub async fn read_stream(
        &self,
        input: &ReadStreamInput,
    ) -> Result<ReadStreamResult> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"SELECT value, "offset" FROM {schema}.streams
               WHERE workflow_uuid = $1 AND key = $2 AND "offset" >= $3
               ORDER BY "offset" ASC"#
        );

        let rows = sqlx::query(&query)
            .bind(&input.workflow_id)
            .bind(&input.key)
            .bind(input.from_offset)
            .fetch_all(self.pg())
            .await?;

        let mut entries = Vec::with_capacity(rows.len());
        let mut closed = false;

        for row in &rows {
            let value: String = row.get("value");
            let offset: i32 = row.get("offset");

            if value == DURADX_STREAM_CLOSED_SENTINEL {
                closed = true;
                break;
            }

            entries.push(StreamEntry { value, offset });
        }

        Ok(ReadStreamResult { entries, closed })
    }
}