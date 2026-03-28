//! ETL Pipeline — Fan-out/Fan-in Example
//!
//! Flow: Fetch sources → Process each in parallel → Aggregate results → Store
//!
//! Demonstrates: go_step for parallelism, error handling, step retries

use duradx::{Config, DuradxContext, WorkflowContext, DuradxError, StepConfig, RetryConfig};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Debug)]
struct EtlInput {
    source_urls: Vec<String>,
    output_table: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct SourceData {
    url: String,
    records: Vec<serde_json::Value>,
    record_count: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct EtlResult {
    total_records: usize,
    sources_processed: usize,
    sources_failed: usize,
    output_table: String,
}

async fn etl_pipeline(
    wf_ctx: WorkflowContext,
    input: EtlInput,
) -> Result<EtlResult, DuradxError> {
    let http_config = StepConfig {
        retries: RetryConfig {
            max_retries: 3,
            base_interval_ms: 500,
            max_interval_ms: 10000,
            backoff_factor: 2.0,
        },
        ..Default::default()
    };

    // ─── Extract: fetch all sources in parallel ───────────────────
    let mut handles = Vec::new();
    for (i, url) in input.source_urls.iter().enumerate() {
        let url = url.clone();
        let cfg = http_config.clone();

        let handle = wf_ctx
            .go_step(&format!("fetch_{i}"), &cfg, move || {
                let url = url.clone();
                async move {
                    // In production: actual HTTP fetch
                    tracing::info!(url = %url, "Fetching source");
                    let records: Vec<serde_json::Value> = fetch_source(&url).await?;
                    let count = records.len();
                    Ok(SourceData {
                        url,
                        records,
                        record_count: count,
                    })
                }
            })
            .await?;

        handles.push(handle);
    }

    // Collect results (fan-in)
    let mut all_data = Vec::new();
    let mut failed = 0usize;
    for handle in handles {
        match handle.await_result().await {
            Ok(data) => all_data.push(data),
            Err(e) => {
                tracing::warn!(error = %e, "Source fetch failed, continuing");
                failed += 1;
            }
        }
    }

    // ─── Transform: process and clean records ─────────────────────
    let transformed = wf_ctx
        .run_as_step("transform", &Default::default(), || {
            let data = all_data.clone();
            async move {
                let mut output = Vec::new();
                for source in &data {
                    for record in &source.records {
                        // Apply transformations
                        let cleaned = transform_record(record)?;
                        output.push(cleaned);
                    }
                }
                tracing::info!(total = output.len(), "Transform complete");
                Ok(output)
            }
        })
        .await?;

    // ─── Load: write to output table ──────────────────────────────
    let total = transformed.len();
    wf_ctx
        .run_as_step("load", &http_config, || {
            let records = transformed.clone();
            let table = input.output_table.clone();
            async move {
                tracing::info!(table = %table, records = records.len(), "Loading to table");
                write_to_table(&table, &records).await?;
                Ok(())
            }
        })
        .await?;

    Ok(EtlResult {
        total_records: total,
        sources_processed: all_data.len(),
        sources_failed: failed,
        output_table: input.output_table,
    })
}

// ─── Stub functions (replace with real implementations) ───────────

async fn fetch_source(url: &str) -> anyhow::Result<Vec<serde_json::Value>> {
    // Simulated fetch
    Ok(vec![
        serde_json::json!({"id": 1, "source": url}),
        serde_json::json!({"id": 2, "source": url}),
    ])
}

fn transform_record(record: &serde_json::Value) -> anyhow::Result<serde_json::Value> {
    // Simulated transform
    Ok(record.clone())
}

async fn write_to_table(table: &str, records: &[serde_json::Value]) -> anyhow::Result<()> {
    tracing::info!(table = %table, count = records.len(), "Wrote records");
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let db_url = std::env::var("DURADX_DATABASE_URL")
        .unwrap_or_else(|_| "sqlite://etl.db".to_string());

    let mut config = Config::new("etl-app", &db_url);
    config.admin_server = true;

    let ctx = DuradxContext::new(config).await?;

    ctx.register_workflow("etl_pipeline", etl_pipeline, 50, Some("ETL Pipeline"));

    // Schedule daily at 2 AM
    ctx.schedule_workflow("etl_pipeline", "0 2 * * *").await?;

    ctx.launch().await?;

    tracing::info!("ETL pipeline service running");
    tokio::signal::ctrl_c().await?;
    ctx.shutdown_with_timeout(Duration::from_secs(60)).await;

    Ok(())
}
