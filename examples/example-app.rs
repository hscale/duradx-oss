//! DuraDX Example Application — Order Processing
//!
//! Demonstrates:
//! - Workflow registration and execution
//! - Checkpointed steps with retry config
//! - Concurrent fan-out steps (go_step)
//! - Durable sleep
//! - Queue-based concurrency control (max 3 concurrent)
//! - External client enqueue pattern
//!
//! Run:
//!   export DURADX_DATABASE_URL=postgres://localhost/duradx_example
//!   cargo run --example example-app

use std::time::Duration;

use duradx::config::Config;
use duradx::context::DuradxContext;
use duradx::error::{DuradxError, Result};
use duradx::queue::WorkflowQueue;
use duradx::step::StepConfig;
use duradx::workflow::{WorkflowContext, WorkflowOption};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Domain types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Item {
    sku: String,
    qty: u32,
    price_cents: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Order {
    id: String,
    customer_id: String,
    items: Vec<Item>,
    total_cents: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct OrderResult {
    order_id: String,
    status: String,
    tracking_id: String,
    processed_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct NotifyInput {
    order_id: String,
    customer_id: String,
    tracking_id: String,
}

// ---------------------------------------------------------------------------
// Workflow: notify_customer
//
// Background workflow triggered after order fulfillment.
// Demonstrates a simple single-step workflow.
// ---------------------------------------------------------------------------

async fn notify_customer(ctx: WorkflowContext, input: NotifyInput) -> Result<()> {
    ctx.run_as_step(
        "send_email",
        &StepConfig::default(),
        || {
            let order_id = input.order_id.clone();
            let customer_id = input.customer_id.clone();
            let tracking_id = input.tracking_id.clone();
            async move {
                // In production: call an email/SMS service here.
                info!(
                    order_id = %order_id,
                    customer_id = %customer_id,
                    tracking_id = %tracking_id,
                    "confirmation email sent"
                );
                Ok::<(), DuradxError>(())
            }
        },
    )
    .await
}

// ---------------------------------------------------------------------------
// Workflow: process_order
//
// Full order processing pipeline demonstrating:
//   1. Validation step
//   2. Concurrent inventory check (go_step fan-out)
//   3. Payment step with retry
//   4. Durable sleep (survives process restart)
//   5. Fulfillment step
//   6. Trigger notify_customer as a child workflow
// ---------------------------------------------------------------------------

async fn process_order(ctx: WorkflowContext, order: Order) -> Result<OrderResult> {
    let order_id = order.id.clone();
    info!(order_id = %order_id, "starting order processing");

    // Step 1: Validate order
    ctx.run_as_step(
        "validate_order",
        &StepConfig::default(),
        || {
            let items = order.items.clone();
            let total = order.total_cents;
            let oid = order_id.clone();
            async move {
                if items.is_empty() {
                    return Err(DuradxError::StepExecution(format!(
                        "order {oid} has no items"
                    )));
                }
                if total == 0 {
                    return Err(DuradxError::StepExecution(format!(
                        "order {oid} has zero total"
                    )));
                }
                info!(order_id = %oid, items = %items.len(), total_cents = %total, "order validated");
                Ok::<(), DuradxError>(())
            }
        },
    )
    .await?;

    // Step 2: Concurrent inventory check — one go_step per item (fan-out)
    //
    // go_step assigns a stable step ID before spawning, so replay is
    // deterministic regardless of task scheduling order.
    let mut handles = Vec::new();
    for item in &order.items {
        let sku = item.sku.clone();
        let qty = item.qty;
        let oid = order_id.clone();
        let handle = ctx.go_step(
            &format!("check_inventory_{sku}"),
            StepConfig::default(),
            move || {
                let sku = sku.clone();
                let oid = oid.clone();
                async move {
                    // Simulate inventory lookup.
                    info!(order_id = %oid, sku = %sku, qty = %qty, "inventory checked");
                    Ok::<bool, DuradxError>(true)
                }
            },
        )?;
        handles.push(handle);
    }

    // Collect all inventory results
    let mut all_available = true;
    for handle in handles {
        let available = handle.await_result().await?;
        if !available {
            all_available = false;
        }
    }

    if !all_available {
        return Err(DuradxError::StepExecution(format!(
            "one or more items out of stock for order {order_id}"
        )));
    }

    // Step 3: Charge payment — with retry (3 attempts, exponential backoff from 500ms)
    //
    // On replay, the stored result is returned immediately without re-executing.
    let payment_ref = ctx
        .run_as_step(
            "charge_payment",
            &StepConfig::new()
                .with_max_retries(3)
                .with_base_interval_ms(500)
                .with_backoff_factor(2.0),
            || {
                let oid = order_id.clone();
                let total = order.total_cents;
                async move {
                    // Simulate payment provider call.
                    let payment_ref = format!("PAY-{}", &Uuid::new_v4().to_string()[..8]);
                    info!(
                        order_id = %oid,
                        total_cents = %total,
                        payment_ref = %payment_ref,
                        "payment charged"
                    );
                    Ok::<String, DuradxError>(payment_ref)
                }
            },
        )
        .await?;

    info!(order_id = %order_id, payment_ref = %payment_ref, "payment confirmed");

    // Step 4: Durable sleep — simulates waiting for async payment confirmation.
    //
    // This sleep is checkpointed. If the process restarts during the sleep,
    // the workflow resumes and waits only for the remaining duration.
    ctx.sleep(Duration::from_millis(300)).await?;

    // Step 5: Fulfill order — generate tracking ID
    let tracking_id = ctx
        .run_as_step(
            "fulfill_order",
            &StepConfig::default(),
            || {
                let oid = order_id.clone();
                async move {
                    let tracking_id = format!("TRK-{}", &Uuid::new_v4().to_string()[..12].to_uppercase());
                    info!(order_id = %oid, tracking_id = %tracking_id, "order fulfilled");
                    Ok::<String, DuradxError>(tracking_id)
                }
            },
        )
        .await?;

    // Step 6: Trigger customer notification as a child workflow.
    //
    // run_workflow inside a WorkflowContext enqueues a child workflow.
    // The notification runs independently — we don't wait for it here.
    let notify_input = NotifyInput {
        order_id: order_id.clone(),
        customer_id: order.customer_id.clone(),
        tracking_id: tracking_id.clone(),
    };
    let encoded = duradx::serialization::encode(&notify_input)?;
    // Fire-and-forget: kick off notification without blocking fulfillment.
    let _ = ctx
        .run_workflow("notify_customer", Some(encoded), &[])
        .await;

    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;

    Ok(OrderResult {
        order_id,
        status: "fulfilled".to_string(),
        tracking_id,
        processed_at_ms: now_ms,
    })
}

// ---------------------------------------------------------------------------
// Sample data helpers
// ---------------------------------------------------------------------------

fn make_order(n: u32) -> Order {
    Order {
        id: format!("ORD-{n:04}"),
        customer_id: format!("CUST-{n:03}"),
        items: vec![
            Item {
                sku: format!("SKU-A{n}"),
                qty: 1,
                price_cents: 1999,
            },
            Item {
                sku: format!("SKU-B{n}"),
                qty: 2,
                price_cents: 499,
            },
        ],
        total_cents: 2997,
    }
}

// ---------------------------------------------------------------------------
// main
// ---------------------------------------------------------------------------

#[tokio::main]
async fn main() {
    // Initialize tracing — reads RUST_LOG env var; defaults to "info".
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    // Read database URL from environment.
    let db_url = match std::env::var("DURADX_DATABASE_URL") {
        Ok(url) if !url.is_empty() => url,
        _ => {
            eprintln!("error: DURADX_DATABASE_URL is not set");
            eprintln!("  export DURADX_DATABASE_URL=postgres://localhost/duradx_example");
            std::process::exit(1);
        }
    };

    // Build and launch the duradx context.
    let config = Config::new("example-app", db_url.clone());
    let ctx = DuradxContext::new(config).await.unwrap_or_else(|e| {
        eprintln!("error: failed to connect to database: {e}");
        std::process::exit(1);
    });

    // Register the "orders" queue with a concurrency limit of 3.
    // At most 3 orders will be processed simultaneously on this worker.
    let orders_queue = WorkflowQueue::new("orders").with_worker_concurrency(3);
    ctx.register_queue(orders_queue);

    // Register workflow functions before launch.
    //
    // The FQN (fully-qualified name) is the stable identifier used in the DB.
    // The optional custom_name arg allows a shorter name for run_workflow calls.
    ctx.register_workflow("process_order", process_order, 1, None);
    ctx.register_workflow("notify_customer", notify_customer, 0, None);

    // Launch: starts the queue runner, recovery scan, and notification listener.
    ctx.launch().await.unwrap_or_else(|e| {
        eprintln!("error: failed to launch context: {e}");
        std::process::exit(1);
    });

    info!("duradx executor launched — enqueuing 5 sample orders");

    // Enqueue 5 orders via the executor's run_workflow_typed.
    // Orders are placed on the "orders" queue so the queue runner picks them up.
    let mut handles = Vec::new();
    for n in 1u32..=5 {
        let order = make_order(n);
        match ctx
            .run_workflow_typed::<Order, OrderResult>(
                "process_order",
                order,
                &[WorkflowOption::WithQueue("orders".to_string())],
            )
            .await
        {
            Ok(handle) => {
                info!(order_n = %n, workflow_id = %handle.get_workflow_id(), "order enqueued");
                handles.push((n, handle));
            }
            Err(e) => warn!(order_n = %n, error = %e, "failed to enqueue order"),
        }
    }

    // ---------------------------------------------------------------------------
    // External client pattern
    //
    // A Client can enqueue workflows from any process that has DB access —
    // HTTP handlers, CLI tools, cron jobs — without running an executor.
    // ---------------------------------------------------------------------------
    {
        use duradx::client::{Client, ClientConfig};

        let client_cfg = ClientConfig::new(db_url.clone());

        match Client::new(client_cfg).await {
            Ok(client) => {
                let bonus_order = make_order(99);
                let input_json = serde_json::to_value(&bonus_order)
                    .expect("serialization failed");
                match client
                    .enqueue(
                        "orders",
                        "process_order",
                        input_json,
                        &[],
                    )
                    .await
                {
                    Ok(handle) => info!(workflow_id = %handle.get_workflow_id(), "bonus order enqueued via external client"),
                    Err(e) => warn!(error = %e, "external client enqueue failed"),
                }
            }
            Err(e) => warn!(error = %e, "external client connect failed"),
        }
    }

    // Wait for all 5 direct-enqueued orders to complete.
    for (n, mut handle) in handles {
        match tokio::time::timeout(Duration::from_secs(30), handle.get_result()).await {
            Ok(Ok(result)) => {
                info!(
                    order_n = %n,
                    order_id = %result.order_id,
                    status = %result.status,
                    tracking_id = %result.tracking_id,
                    "order complete"
                );
            }
            Ok(Err(e)) => {
                warn!(order_n = %n, error = %e, "order failed");
            }
            Err(_) => {
                warn!(order_n = %n, "order timed out after 30s");
            }
        }
    }

    info!("all orders processed — shutting down");
    ctx.shutdown().await;
}