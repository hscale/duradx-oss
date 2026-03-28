# Testing DuraDX Workflows

Testing durable workflows requires verifying not just the happy path, but also replay correctness, retry behavior, and recovery. DuraDX makes this easy with SQLite in-memory support.

## Quick start: SQLite in-memory tests

Every test gets an isolated, ephemeral database — no cleanup needed.

```rust
use duradx::{Config, DuradxContext};
use std::time::Duration;

#[tokio::test]
async fn test_order_workflow() {
    // Ephemeral in-memory database — fast, isolated
    let config = Config::new("test-app", "sqlite::memory:");
    let ctx = DuradxContext::new(config).await.expect("init");

    ctx.register_workflow(
        "process_order",
        |wf_ctx, order_id: String| async move {
            let validated = wf_ctx
                .run_as_step("validate", &Default::default(), || async {
                    Ok(format!("valid:{order_id}"))
                })
                .await?;

            let charged = wf_ctx
                .run_as_step("charge", &Default::default(), || async {
                    Ok(format!("charged:{validated}"))
                })
                .await?;

            Ok(charged)
        },
        50,
        None,
    );

    ctx.launch().await.expect("launch");

    let handle = ctx
        .run_workflow_typed("process_order", "ORD-42".to_string(), vec![])
        .await
        .expect("run");

    let result: String = handle.get_result().await.expect("result");
    assert_eq!(result, "charged:valid:ORD-42");

    ctx.shutdown_with_timeout(Duration::from_secs(5)).await;
}
```

## Testing step retry behavior

Verify that transient failures are retried correctly.

```rust
use duradx::{Config, DuradxContext, StepConfig, RetryConfig};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

#[tokio::test]
async fn test_retry_on_transient_failure() {
    let config = Config::new("test-app", "sqlite::memory:");
    let ctx = DuradxContext::new(config).await.expect("init");

    let attempt_count = Arc::new(AtomicU32::new(0));
    let counter = attempt_count.clone();

    ctx.register_workflow(
        "flaky_workflow",
        move |wf_ctx, _input: ()| {
            let counter = counter.clone();
            async move {
                let retry_config = StepConfig {
                    retries: RetryConfig {
                        max_retries: 3,
                        base_interval_ms: 10, // fast for tests
                        max_interval_ms: 100,
                        backoff_factor: 2.0,
                    },
                    ..Default::default()
                };

                let result = wf_ctx
                    .run_as_step("flaky_call", &retry_config, || {
                        let counter = counter.clone();
                        async move {
                            let n = counter.fetch_add(1, Ordering::SeqCst);
                            if n < 2 {
                                Err(anyhow::anyhow!("transient error"))
                            } else {
                                Ok("success on attempt 3".to_string())
                            }
                        }
                    })
                    .await?;

                Ok(result)
            }
        },
        50,
        None,
    );

    ctx.launch().await.expect("launch");

    let handle = ctx
        .run_workflow_typed("flaky_workflow", (), vec![])
        .await
        .expect("run");

    let result: String = handle.get_result().await.expect("result");
    assert_eq!(result, "success on attempt 3");
    assert_eq!(attempt_count.load(Ordering::SeqCst), 3);
}
```

## Testing recovery and replay

The most important DuraDX property: completed steps are never re-executed on recovery.

```rust
use duradx::{Config, DuradxContext};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

#[tokio::test]
async fn test_replay_does_not_reexecute_completed_steps() {
    let db_path = "/tmp/test-replay.db";
    let _ = std::fs::remove_file(db_path); // clean slate

    let step1_calls = Arc::new(AtomicU32::new(0));
    let step2_calls = Arc::new(AtomicU32::new(0));

    // --- First execution: complete step 1, fail on step 2 ---
    {
        let s1 = step1_calls.clone();
        let s2 = step2_calls.clone();
        let config = Config::new("test-app", &format!("sqlite://{db_path}"));
        let ctx = DuradxContext::new(config).await.expect("init");

        ctx.register_workflow(
            "replay_test",
            move |wf_ctx, _: ()| {
                let s1 = s1.clone();
                let s2 = s2.clone();
                async move {
                    wf_ctx
                        .run_as_step("step1", &Default::default(), || {
                            let s1 = s1.clone();
                            async move {
                                s1.fetch_add(1, Ordering::SeqCst);
                                Ok("step1-done".to_string())
                            }
                        })
                        .await?;

                    wf_ctx
                        .run_as_step("step2", &Default::default(), || {
                            let s2 = s2.clone();
                            async move {
                                let n = s2.fetch_add(1, Ordering::SeqCst);
                                if n == 0 {
                                    Err(anyhow::anyhow!("crash"))
                                } else {
                                    Ok("step2-done".to_string())
                                }
                            }
                        })
                        .await?;

                    Ok("complete".to_string())
                }
            },
            50,
            None,
        );

        ctx.launch().await.expect("launch");
        let handle = ctx
            .run_workflow_typed("replay_test", (), vec![])
            .await
            .expect("run");

        // This will fail because step2 errors on first attempt
        let _ = handle.get_result().await;
        ctx.shutdown().await;
    }

    assert_eq!(step1_calls.load(Ordering::SeqCst), 1);
    assert_eq!(step2_calls.load(Ordering::SeqCst), 1);

    // --- Recovery: step1 should NOT re-execute, step2 retries ---
    {
        let s1 = step1_calls.clone();
        let s2 = step2_calls.clone();
        let config = Config::new("test-app", &format!("sqlite://{db_path}"));
        let ctx = DuradxContext::new(config).await.expect("init");

        // Same registration — required for recovery
        ctx.register_workflow(
            "replay_test",
            move |wf_ctx, _: ()| {
                let s1 = s1.clone();
                let s2 = s2.clone();
                async move {
                    wf_ctx
                        .run_as_step("step1", &Default::default(), || {
                            let s1 = s1.clone();
                            async move {
                                s1.fetch_add(1, Ordering::SeqCst);
                                Ok("step1-done".to_string())
                            }
                        })
                        .await?;

                    wf_ctx
                        .run_as_step("step2", &Default::default(), || {
                            let s2 = s2.clone();
                            async move {
                                s2.fetch_add(1, Ordering::SeqCst);
                                Ok("step2-done".to_string())
                            }
                        })
                        .await?;

                    Ok("complete".to_string())
                }
            },
            50,
            None,
        );

        ctx.launch().await.expect("launch"); // triggers recovery
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        ctx.shutdown().await;
    }

    // step1 was NOT called again (replayed from checkpoint)
    assert_eq!(step1_calls.load(Ordering::SeqCst), 1);
    // step2 was called again (retry after recovery)
    assert_eq!(step2_calls.load(Ordering::SeqCst), 2);

    let _ = std::fs::remove_file(db_path);
}
```

## Testing human-in-the-loop flows

Test approval workflows by simulating external input.

```rust
use duradx::{Config, DuradxContext, Client};
use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize, Clone)]
struct ApprovalDecision {
    approved: bool,
    approver: String,
}

#[tokio::test]
async fn test_approval_workflow() {
    let config = Config::new("test-app", "sqlite::memory:");
    let ctx = DuradxContext::new(config.clone()).await.expect("init");

    ctx.register_workflow(
        "needs_approval",
        |wf_ctx, amount: f64| async move {
            // Wait for human approval (5s timeout for test)
            let decision: Option<ApprovalDecision> = wf_ctx
                .recv("approval", Some(std::time::Duration::from_secs(5)))
                .await;

            match decision {
                Some(d) if d.approved => Ok(format!("approved by {}", d.approver)),
                Some(d) => Ok(format!("rejected by {}", d.approver)),
                None => Ok("timed out".to_string()),
            }
        },
        50,
        None,
    );

    ctx.launch().await.expect("launch");

    let handle = ctx
        .run_workflow_typed("needs_approval", 500.0, vec![])
        .await
        .expect("run");

    let workflow_id = handle.workflow_id().to_string();

    // Simulate human approval via Client
    let client = Client::new(config).await.expect("client");
    client
        .send(
            &workflow_id,
            &ApprovalDecision {
                approved: true,
                approver: "alice".to_string(),
            },
            "approval",
        )
        .await
        .expect("send");

    let result: String = handle.get_result().await.expect("result");
    assert_eq!(result, "approved by alice");
}
```

## Integration tests with PostgreSQL

For CI environments, use a real PostgreSQL database.

```rust
// tests/integration.rs
use duradx::{Config, DuradxContext};

fn pg_url() -> String {
    std::env::var("TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://postgres:postgres@localhost:5432/duradx_test".to_string())
}

#[tokio::test]
#[ignore] // Run with: cargo test -- --ignored
async fn test_with_postgres() {
    let config = Config::new("integration-test", &pg_url());
    let ctx = DuradxContext::new(config).await.expect("init");

    // ... same test patterns as above, but with real Postgres
    ctx.shutdown().await;
}
```

**CI setup (GitHub Actions):**

```yaml
jobs:
  test:
    runs-on: ubuntu-latest
    services:
      postgres:
        image: postgres:16
        env:
          POSTGRES_PASSWORD: postgres
          POSTGRES_DB: duradx_test
        ports: ["5432:5432"]
        options: >-
          --health-cmd pg_isready
          --health-interval 10s
          --health-timeout 5s
          --health-retries 5
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - run: cargo test
      - run: cargo test -- --ignored
        env:
          TEST_DATABASE_URL: postgres://postgres:postgres@localhost:5432/duradx_test
```

## Testing checklist

| What to test | How | Priority |
|-------------|-----|----------|
| Happy path | Run workflow, assert output | High |
| Step failure + retry | Inject failures, verify retry count | High |
| Recovery/replay | Two-phase test with file-backed SQLite | High |
| Human-in-the-loop | Use Client.send() to simulate | Medium |
| Timeout behavior | Use short timeouts in tests | Medium |
| Concurrent workflows | Run multiple in parallel, verify isolation | Medium |
| Queue behavior | Enqueue + verify ordering/priority | Low |

## Tips

- Use `sqlite::memory:` for fast, isolated unit tests
- Use file-backed SQLite (`sqlite:///tmp/test.db`) when testing recovery across restarts
- Set short timeouts in tests (seconds, not minutes)
- Use `Arc<AtomicU32>` to count step executions and verify replay behavior
- Always `shutdown()` or `shutdown_with_timeout()` at the end of tests
- Mark Postgres tests with `#[ignore]` so `cargo test` stays fast
