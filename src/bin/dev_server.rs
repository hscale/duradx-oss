//! Dev server for duradx-console QA/QC.
//!
//! Each restart generates fresh UUIDs for slow_job so they always start as RUNNING.
//!
//! Starts the DuraDX runtime with:
//!   - Admin server on port 3001
//!   - 6 registered sample workflows (+ 1 slow + 1 failing)
//!   - Seeds ~30 workflow runs across different statuses on startup
//!   - Schedulers: health_check every 30s, report_generation every 2min
//!
//! Run:
//!   DURADX_DATABASE_URL=postgres://duradx:duradx@localhost:5432/duradx cargo run --bin dev_server

use std::time::Duration;
use tokio::time::sleep;
use tracing::info;
use uuid::Uuid;

use duradx::admin::AdminServer;
use duradx::config::Config;
use duradx::context::DuradxContext;
use duradx::declarative::DeclarativeWorkflowEngine;
use duradx::error::Result;
use duradx::queue::WorkflowQueue;
use duradx::workflow::{WorkflowContext, WorkflowOption};

// ---------------------------------------------------------------------------
// Sample workflow functions
// ---------------------------------------------------------------------------

async fn order_processing(ctx: WorkflowContext, input: serde_json::Value) -> Result<serde_json::Value> {
    let order_id = input.get("order_id").and_then(|v| v.as_str()).unwrap_or("unknown").to_string();

    let validated: String = ctx
        .run_as_step("validate_order", &Default::default(), || async {
            sleep(Duration::from_millis(50)).await;
            Ok(format!("order {} validated", order_id))
        })
        .await?;

    let charged: String = ctx
        .run_as_step("charge_payment", &Default::default(), || async {
            sleep(Duration::from_millis(80)).await;
            Ok("payment charged: $99.00".to_string())
        })
        .await?;

    let shipped: String = ctx
        .run_as_step("ship_order", &Default::default(), || async {
            sleep(Duration::from_millis(60)).await;
            Ok("order shipped via FedEx".to_string())
        })
        .await?;

    Ok(serde_json::json!({
        "order_id": order_id,
        "steps": [validated, charged, shipped],
        "status": "completed"
    }))
}

async fn user_onboarding(ctx: WorkflowContext, input: serde_json::Value) -> Result<serde_json::Value> {
    let email = input.get("email").and_then(|v| v.as_str()).unwrap_or("user@example.com").to_string();
    let name = input.get("name").and_then(|v| v.as_str()).unwrap_or("New User").to_string();

    let _account: String = ctx
        .run_as_step("create_account", &Default::default(), || async {
            sleep(Duration::from_millis(40)).await;
            Ok("account created in db".to_string())
        })
        .await?;

    let _email_sent: String = ctx
        .run_as_step("send_welcome_email", &Default::default(), || async {
            sleep(Duration::from_millis(30)).await;
            Ok("welcome email queued".to_string())
        })
        .await?;

    let _profile: String = ctx
        .run_as_step("setup_profile", &Default::default(), || async {
            sleep(Duration::from_millis(20)).await;
            Ok("default profile created".to_string())
        })
        .await?;

    Ok(serde_json::json!({
        "email": email,
        "name": name,
        "onboarding": "complete"
    }))
}

async fn data_pipeline(ctx: WorkflowContext, input: serde_json::Value) -> Result<serde_json::Value> {
    let dataset = input.get("dataset").and_then(|v| v.as_str()).unwrap_or("events").to_string();

    let extracted: i64 = ctx
        .run_as_step("extract", &Default::default(), || async {
            sleep(Duration::from_millis(100)).await;
            Ok(15_432_i64)
        })
        .await?;

    let transformed: i64 = ctx
        .run_as_step("transform", &Default::default(), || async {
            sleep(Duration::from_millis(150)).await;
            Ok(15_210_i64)
        })
        .await?;

    let loaded: String = ctx
        .run_as_step("load", &Default::default(), || async {
            sleep(Duration::from_millis(80)).await;
            Ok("loaded to warehouse".to_string())
        })
        .await?;

    Ok(serde_json::json!({
        "dataset": dataset,
        "rows_extracted": extracted,
        "rows_loaded": transformed,
        "sink": loaded
    }))
}

async fn report_generation(ctx: WorkflowContext, input: serde_json::Value) -> Result<serde_json::Value> {
    let report_type = input.get("type").and_then(|v| v.as_str()).unwrap_or("weekly").to_string();

    let _data: String = ctx
        .run_as_step("fetch_data", &Default::default(), || async {
            sleep(Duration::from_millis(60)).await;
            Ok("1200 rows fetched".to_string())
        })
        .await?;

    let _rendered: String = ctx
        .run_as_step("render_report", &Default::default(), || async {
            sleep(Duration::from_millis(90)).await;
            Ok("PDF rendered: 24 pages".to_string())
        })
        .await?;

    let _delivered: String = ctx
        .run_as_step("deliver_report", &Default::default(), || async {
            sleep(Duration::from_millis(30)).await;
            Ok("emailed to 5 recipients".to_string())
        })
        .await?;

    Ok(serde_json::json!({
        "type": report_type,
        "pages": 24,
        "recipients": 5
    }))
}

async fn health_check(ctx: WorkflowContext, input: serde_json::Value) -> Result<serde_json::Value> {
    let service = input.get("service").and_then(|v| v.as_str()).unwrap_or("api").to_string();

    let status: String = ctx
        .run_as_step("ping_service", &Default::default(), || async {
            sleep(Duration::from_millis(20)).await;
            Ok("200 OK".to_string())
        })
        .await?;

    Ok(serde_json::json!({
        "service": service,
        "status": status,
        "latency_ms": 20
    }))
}

/// Workflow that always fails — used to seed ERROR state rows.
async fn failing_job(_ctx: WorkflowContext, input: serde_json::Value) -> Result<serde_json::Value> {
    let reason = input.get("reason").and_then(|v| v.as_str()).unwrap_or("simulated failure").to_string();
    sleep(Duration::from_millis(30)).await;
    Err(duradx::error::DuradxError::StepExecution(reason))
}

/// Long-running workflow — stays RUNNING for ~60 s so the console shows it.
async fn slow_job(ctx: WorkflowContext, input: serde_json::Value) -> Result<serde_json::Value> {
    let task = input.get("task").and_then(|v| v.as_str()).unwrap_or("batch-export").to_string();

    let _start: String = ctx
        .run_as_step("initialize", &Default::default(), || async {
            sleep(Duration::from_millis(200)).await;
            Ok("initialized".to_string())
        })
        .await?;

    // Long step — keeps workflow RUNNING for ~60 s
    let _processing: String = ctx
        .run_as_step("process_large_dataset", &Default::default(), || async {
            sleep(Duration::from_secs(60)).await;
            Ok("dataset processed".to_string())
        })
        .await?;

    let _finish: String = ctx
        .run_as_step("finalize", &Default::default(), || async {
            sleep(Duration::from_millis(100)).await;
            Ok("finalized and uploaded".to_string())
        })
        .await?;

    Ok(serde_json::json!({"task": task, "status": "done"}))
}

// ---------------------------------------------------------------------------
// Helper: invoke a workflow with a specific ID and wait for completion
// ---------------------------------------------------------------------------

async fn invoke<P: serde::Serialize>(
    ctx: &DuradxContext,
    name: &str,
    id: &str,
    input: P,
) {
    let encoded = match duradx::serialization::encode(&input) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(id = %id, error = %e, "failed to encode input");
            return;
        }
    };

    match ctx
        .run_workflow(
            name,
            Some(encoded),
            &[WorkflowOption::WithWorkflowID(id.to_string())],
        )
        .await
    {
        Ok(mut h) => {
            let _ = h.get_result_raw().await;
            info!(id = %id, workflow = %name, "done");
        }
        Err(e) => tracing::warn!(id = %id, workflow = %name, error = %e, "workflow error"),
    }
}

/// Fire-and-forget: start a workflow but don't await the result (leaves it RUNNING).
async fn invoke_background<P: serde::Serialize>(
    ctx: &DuradxContext,
    name: &str,
    id: &str,
    input: P,
) {
    let encoded = match duradx::serialization::encode(&input) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(id = %id, error = %e, "failed to encode input");
            return;
        }
    };

    match ctx
        .run_workflow(
            name,
            Some(encoded),
            &[WorkflowOption::WithWorkflowID(id.to_string())],
        )
        .await
    {
        Ok(_) => info!(id = %id, workflow = %name, "started in background"),
        Err(e) => tracing::warn!(id = %id, workflow = %name, error = %e, "start error"),
    }
}

// ---------------------------------------------------------------------------
// Seed sample workflows
// ---------------------------------------------------------------------------

async fn seed_workflows(ctx: &DuradxContext) {
    info!("Seeding sample workflow runs...");

    // 8 order_processing runs — all SUCCESS
    let orders = [
        ("order-0001", serde_json::json!({"order_id": "ORD-1001", "customer": "Alice"})),
        ("order-0002", serde_json::json!({"order_id": "ORD-1002", "customer": "Bob"})),
        ("order-0003", serde_json::json!({"order_id": "ORD-1003", "customer": "Carol"})),
        ("order-0004", serde_json::json!({"order_id": "ORD-1004", "customer": "Dave"})),
        ("order-0005", serde_json::json!({"order_id": "ORD-1005", "customer": "Eve"})),
        ("order-0006", serde_json::json!({"order_id": "ORD-1006", "customer": "Frank"})),
        ("order-0007", serde_json::json!({"order_id": "ORD-1007", "customer": "Grace"})),
        ("order-0008", serde_json::json!({"order_id": "ORD-1008", "customer": "Heidi"})),
    ];
    for (id, input) in orders {
        invoke(ctx, "order_processing", id, input).await;
    }

    // 5 user_onboarding runs — all SUCCESS
    let users = [
        ("onboard-0001", serde_json::json!({"email": "alice@example.com", "name": "Alice"})),
        ("onboard-0002", serde_json::json!({"email": "bob@example.com",   "name": "Bob"})),
        ("onboard-0003", serde_json::json!({"email": "carol@example.com", "name": "Carol"})),
        ("onboard-0004", serde_json::json!({"email": "dave@example.com",  "name": "Dave"})),
        ("onboard-0005", serde_json::json!({"email": "eve@example.com",   "name": "Eve"})),
    ];
    for (id, input) in users {
        invoke(ctx, "user_onboarding", id, input).await;
    }

    // 4 data_pipeline runs — all SUCCESS
    let datasets = [
        ("pipeline-0001", serde_json::json!({"dataset": "events"})),
        ("pipeline-0002", serde_json::json!({"dataset": "users"})),
        ("pipeline-0003", serde_json::json!({"dataset": "transactions"})),
        ("pipeline-0004", serde_json::json!({"dataset": "metrics"})),
    ];
    for (id, input) in datasets {
        invoke(ctx, "data_pipeline", id, input).await;
    }

    // 3 report_generation runs — all SUCCESS
    let reports = [
        ("report-0001", serde_json::json!({"type": "daily"})),
        ("report-0002", serde_json::json!({"type": "weekly"})),
        ("report-0003", serde_json::json!({"type": "monthly"})),
    ];
    for (id, input) in reports {
        invoke(ctx, "report_generation", id, input).await;
    }

    // 3 health_check runs — all SUCCESS
    let checks = [
        ("health-0001", serde_json::json!({"service": "api"})),
        ("health-0002", serde_json::json!({"service": "db"})),
        ("health-0003", serde_json::json!({"service": "cache"})),
    ];
    for (id, input) in checks {
        invoke(ctx, "health_check", id, input).await;
    }

    // 4 failing_job runs — all land as ERROR
    let failures = [
        ("fail-0001", serde_json::json!({"reason": "payment gateway timeout"})),
        ("fail-0002", serde_json::json!({"reason": "invalid SKU in order"})),
        ("fail-0003", serde_json::json!({"reason": "downstream service unavailable"})),
        ("fail-0004", serde_json::json!({"reason": "rate limit exceeded"})),
    ];
    for (id, input) in failures {
        invoke(ctx, "failing_job", id, input).await;
    }

    // 2 slow_job runs — fresh UUIDs each restart so they always start as RUNNING
    let slow_id1 = format!("slow-{}", &Uuid::new_v4().to_string()[..8]);
    let slow_id2 = format!("slow-{}", &Uuid::new_v4().to_string()[..8]);
    invoke_background(ctx, "slow_job", &slow_id1, serde_json::json!({"task": "batch-export-q1"})).await;
    invoke_background(ctx, "slow_job", &slow_id2, serde_json::json!({"task": "ml-feature-backfill"})).await;

    info!("Seeding complete: 29 workflows seeded (4 ERROR, 2 RUNNING[{}+{}], rest SUCCESS).", slow_id1, slow_id2);
}

// ---------------------------------------------------------------------------
// Main
// ---------------------------------------------------------------------------

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_writer(std::io::stderr)
        .init();

    let db_url = std::env::var("DURADX_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://duradx:duradx@localhost:5432/duradx".to_string());

    info!("Starting DuraDX dev server...");

    let admin_port: u16 = std::env::var("DURADX_ADMIN_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3001);

    info!(port = admin_port, "Admin server port configured");

    let mut cfg = Config::new("dev-server", db_url);
    cfg.admin_server_port = admin_port;

    let ctx = DuradxContext::new(cfg).await?;

    // Register sample workflows
    ctx.register_workflow(
        "order_processing",
        |wf_ctx: WorkflowContext, input: serde_json::Value| -> _ {
            order_processing(wf_ctx, input)
        },
        0,
        None,
    );
    ctx.register_workflow(
        "user_onboarding",
        |wf_ctx: WorkflowContext, input: serde_json::Value| -> _ {
            user_onboarding(wf_ctx, input)
        },
        0,
        None,
    );
    ctx.register_workflow(
        "data_pipeline",
        |wf_ctx: WorkflowContext, input: serde_json::Value| -> _ {
            data_pipeline(wf_ctx, input)
        },
        0,
        None,
    );
    ctx.register_workflow(
        "report_generation",
        |wf_ctx: WorkflowContext, input: serde_json::Value| -> _ {
            report_generation(wf_ctx, input)
        },
        0,
        None,
    );
    ctx.register_workflow(
        "health_check",
        |wf_ctx: WorkflowContext, input: serde_json::Value| -> _ {
            health_check(wf_ctx, input)
        },
        0,
        None,
    );
    ctx.register_workflow(
        "failing_job",
        |wf_ctx: WorkflowContext, input: serde_json::Value| -> _ {
            failing_job(wf_ctx, input)
        },
        0,
        None,
    );
    ctx.register_workflow(
        "slow_job",
        |wf_ctx: WorkflowContext, input: serde_json::Value| -> _ {
            slow_job(wf_ctx, input)
        },
        0,
        None,
    );

    // Register default queue
    ctx.register_queue(WorkflowQueue::new("default").with_worker_concurrency(10));
    // Register internal queue so the scheduler's fired workflows get polled and executed
    ctx.register_queue(WorkflowQueue::new("_duradx_internal").with_worker_concurrency(10));
    // Register ClipAI agent execution queue
    ctx.register_queue(WorkflowQueue::new("example-agents").with_worker_concurrency(5));

    // Register generic inline declarative runner for ClipAI agents.
    // Input: {"definition": <WorkflowDefinition>, "input": <Value>}
    // This must be registered before ctx.launch().
    let engine = DeclarativeWorkflowEngine::new();
    engine.register_inline_runner_with_input(&ctx, "example_agent_pipeline");

    // Register schedulers
    // health_check every 30 seconds: "0/30 * * * * * *"
    ctx.schedule_workflow("health_check", "0/30 * * * * * *").await;
    // report_generation every 2 minutes: "0 0/2 * * * * *"
    ctx.schedule_workflow("report_generation", "0 0/2 * * * * *").await;

    ctx.launch().await?;

    let _admin = AdminServer::start(ctx.clone(), admin_port)
        .await
        .expect("failed to start admin server");
    info!(port = admin_port, "Admin server listening on http://0.0.0.0:{}", admin_port);

    // Seed sample data in background so admin server is already up
    let ctx_seed = ctx.clone();
    tokio::spawn(async move {
        sleep(Duration::from_millis(300)).await;
        seed_workflows(&ctx_seed).await;
        info!("Dev server ready. Open http://localhost:5173 in your browser.");
        info!("Scheduled: health_check every 30s, report_generation every 2min.");
    });

    info!("Press Ctrl+C to stop.");
    tokio::signal::ctrl_c().await?;
    info!("Shutting down...");
    ctx.shutdown().await;

    Ok(())
}