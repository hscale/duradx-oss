// SQL query implementations for the system database.
//
// Each submodule groups related queries (workflow status, operation outputs,
// notifications, streams, queues, etc.).

pub mod events;
pub mod lease;
pub mod notification;
pub mod operation;
pub mod patch;
pub mod permissions;
pub mod queue;
pub mod scheduler;
pub mod sleep;
pub mod stream;
pub mod worker;
pub mod workflow;

use sqlx::Arguments;

/// Dynamic SQL query builder for constructing parameterized WHERE clauses.
///
/// Manages positional parameter numbering ($1, $2, ...) and collects
/// bind arguments for use with sqlx runtime queries.
pub(crate) struct QueryBuilder {
    pub where_clauses: Vec<String>,
    pub args: Vec<QueryArg>,
    pub arg_counter: i32,
}

/// A query argument that can be bound to a sqlx query.
///
/// We store args as an enum of supported types so we can bind them
/// dynamically at query execution time.
#[derive(Debug, Clone)]
pub(crate) enum QueryArg {
    String(String),
    I64(i64),
    I32(i32),
    OptString(Option<String>),
    OptI64(Option<i64>),
    StringVec(Vec<String>),
}

impl QueryBuilder {
    pub fn new() -> Self {
        Self {
            where_clauses: Vec::new(),
            args: Vec::new(),
            arg_counter: 0,
        }
    }

    /// Next parameter placeholder ($N) and increment counter.
    pub fn next_param(&mut self) -> String {
        self.arg_counter += 1;
        format!("${}", self.arg_counter)
    }

    /// Add `column = ANY($N)` filter for a list of string values.
    pub fn add_where_any_str(&mut self, column: &str, values: &[String]) {
        if values.is_empty() {
            return;
        }
        let param = self.next_param();
        self.where_clauses.push(format!("{column} = ANY({param})"));
        self.args.push(QueryArg::StringVec(values.to_vec()));
    }

    /// Add `NOT ({column} = ANY($N))` filter to exclude rows matching any value.
    pub fn add_where_not_any_str(&mut self, column: &str, values: &[String]) {
        if values.is_empty() {
            return;
        }
        let param = self.next_param();
        self.where_clauses
            .push(format!("NOT ({column} = ANY({param}))"));
        self.args.push(QueryArg::StringVec(values.to_vec()));
    }

    /// Add `column IS NOT NULL` filter.
    pub fn add_where_is_not_null(&mut self, column: &str) {
        self.where_clauses.push(format!("{column} IS NOT NULL"));
    }

    /// Add `column LIKE ANY($N)` with a suffix appended to each value.
    /// Used for prefix matching: value becomes `value%`.
    pub fn add_where_like_any(&mut self, column: &str, values: &[String], suffix: &str) {
        if values.is_empty() {
            return;
        }
        let patterned: Vec<String> = values.iter().map(|v| format!("{v}{suffix}")).collect();
        let param = self.next_param();
        self.where_clauses.push(format!("{column} LIKE ANY({param})"));
        self.args.push(QueryArg::StringVec(patterned));
    }

    /// Add `column >= $N` filter with i64 value.
    pub fn add_where_gte_i64(&mut self, column: &str, value: i64) {
        let param = self.next_param();
        self.where_clauses.push(format!("{column} >= {param}"));
        self.args.push(QueryArg::I64(value));
    }

    /// Add `column <= $N` filter with i64 value.
    pub fn add_where_lte_i64(&mut self, column: &str, value: i64) {
        let param = self.next_param();
        self.where_clauses.push(format!("{column} <= {param}"));
        self.args.push(QueryArg::I64(value));
    }

    /// Add LIMIT $N, returns the param placeholder string.
    pub fn add_limit(&mut self, limit: i64) -> String {
        let param = self.next_param();
        self.args.push(QueryArg::I64(limit));
        param
    }

    /// Add OFFSET $N, returns the param placeholder string.
    pub fn add_offset(&mut self, offset: i64) -> String {
        let param = self.next_param();
        self.args.push(QueryArg::I64(offset));
        param
    }

    /// Build the WHERE clause string. Empty string if no clauses.
    pub fn where_clause(&self) -> String {
        if self.where_clauses.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", self.where_clauses.join(" AND "))
        }
    }
}

/// Bind all QueryBuilder args into a `PgArguments` for use with `sqlx::query_with`.
pub(crate) fn bind_query_args(args: &[QueryArg], pg_args: &mut sqlx::postgres::PgArguments) {
    for arg in args {
        match arg {
            QueryArg::String(v) => {
                pg_args.add(v.as_str()).expect("bind String");
            }
            QueryArg::I64(v) => {
                pg_args.add(*v).expect("bind I64");
            }
            QueryArg::I32(v) => {
                pg_args.add(*v).expect("bind I32");
            }
            QueryArg::OptString(v) => {
                pg_args.add(v.as_deref()).expect("bind OptString");
            }
            QueryArg::OptI64(v) => {
                pg_args.add(*v).expect("bind OptI64");
            }
            QueryArg::StringVec(v) => {
                pg_args.add(v.as_slice()).expect("bind StringVec");
            }
        }
    }
}