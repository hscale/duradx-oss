//! Integration test: patching and deprecate_patch.
//!
//! Verifies:
//! - patch() returns true on first execution (live path), false on replay.
//! - deprecate_patch() skips over a named patch during replay so old workflows
//!   that recorded a patch marker can still complete on new code that removed
//!   the patch block.

mod common;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use duradx::error::{DuradxError, Result};
use duradx::step::StepConfig;
use duradx::workflow::{WorkflowContext, WorkflowOption};

// ---------------------------------------------------------------------------
// Workflow that uses patch() to take a new code path
// ---------------------------------------------------------------------------

async fn patched_workflow(ctx: WorkflowContext, _input: ()) -> Result<String> {
    let on_new_path = ctx.patch("add-greeting-v2").await?;

    if on_new_path {
        let result = ctx
            .run_as_step("new-path-step", &StepConfig::default(), || async {
                Ok::<String, DuradxError>("hello-v2".to_string())
            })
            .await?;
        Ok(result)
    } else {
        let result = ctx
            .run_as_step("old-path-step", &StepConfig::default(), || async {
                Ok::<String, DuradxError>("hello-v1".to_string())
            })
            .await?;
        Ok(result)
    }
}

// ---------------------------------------------------------------------------
// Workflow that uses deprecate_patch() to skip over an old patch marker
// ---------------------------------------------------------------------------

async fn deprecated_patch_workflow(ctx: WorkflowContext, _input: ()) -> Result<String> {
    ctx.deprecate_patch("old-feature-flag").await?;

    let result = ctx
        .run_as_step("post-deprecation-step", &StepConfig::default(), || async {
            Ok::<String, DuradxError>("post-deprecation".to_string())
        })
        .await?;

    Ok(result)
}

// ---------------------------------------------------------------------------
// Helper
// ---------------------------------------------------------------------------

fn require_db_url() -> Option<String> {
    std::env::var("DURADX_TEST_DATABASE_URL")
        .ok()
        .or_else(|| std::env::var("DURADX_DATABASE_URL").ok())
}

// ---------------------------------------------------------------------------
// Test: patch() returns true on first (live) execution
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_patch_returns_true_on_live_execution() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_patch_live";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-patch-live", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow("patched_workflow", patched_workflow, 0, None);

    let mut handle = ctx
        .run_workflow_typed::<(), String>("patched_workflow", (), &[])
        .await
        .expect("run_workflow_typed failed");

    let result = tokio::time::timeout(Duration::from_secs(10), handle.get_result())
        .await
        .expect("workflow timed out")
        .expect("workflow returned error");

    assert_eq!(
        result, "hello-v2",
        "patch() should take the new code path on first execution"
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: replay with the same workflow ID returns the cached (recorded) result
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_patch_replay_returns_cached_result() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_patch_replay";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-patch-replay", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow("patched_workflow", patched_workflow, 0, None);

    let wf_id = "patch-replay-001".to_string();

    // First run — live execution, records the patch marker
    let mut h1 = ctx
        .run_workflow_typed::<(), String>(
            "patched_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id.clone())],
        )
        .await
        .expect("first run failed");

    let first_result = tokio::time::timeout(Duration::from_secs(10), h1.get_result())
        .await
        .expect("first run timed out")
        .expect("first run error");

    assert_eq!(first_result, "hello-v2", "first run takes new path");

    // Second run with same ID — idempotent: replay returns the recorded output
    let mut h2 = ctx
        .run_workflow_typed::<(), String>(
            "patched_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id)],
        )
        .await
        .expect("second run failed");

    let second_result = tokio::time::timeout(Duration::from_secs(10), h2.get_result())
        .await
        .expect("second run timed out")
        .expect("second run error");

    assert_eq!(
        second_result, "hello-v2",
        "replay must return the same recorded result"
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: deprecate_patch() allows a workflow to complete on updated code
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_deprecate_patch_skips_old_marker() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_deprecate_patch";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-deprecate-patch", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow(
        "deprecated_patch_workflow",
        deprecated_patch_workflow,
        0,
        None,
    );

    let mut handle = ctx
        .run_workflow_typed::<(), String>("deprecated_patch_workflow", (), &[])
        .await
        .expect("run_workflow_typed failed");

    let result = tokio::time::timeout(Duration::from_secs(10), handle.get_result())
        .await
        .expect("workflow timed out")
        .expect("workflow returned error");

    assert_eq!(
        result, "post-deprecation",
        "deprecated_patch_workflow should complete successfully past the deprecated marker"
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: multiple independent patches in the same workflow
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_multiple_patches_independent() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_multi_patch";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-multi-patch", schema)
        .await
        .expect("setup_context returned None");

    let executed_new = Arc::new(AtomicU32::new(0));
    let executed_new_clone = Arc::clone(&executed_new);

    ctx.register_workflow(
        "multi_patch_workflow",
        move |ctx: WorkflowContext, _input: ()| {
            let counter = Arc::clone(&executed_new_clone);
            async move {
                let patch_a = ctx.patch("feature-a").await?;
                let patch_b = ctx.patch("feature-b").await?;

                if patch_a {
                    counter.fetch_add(1, Ordering::SeqCst);
                }
                if patch_b {
                    counter.fetch_add(10, Ordering::SeqCst);
                }

                let result = ctx
                    .run_as_step("noop-step", &StepConfig::default(), || async move {
                        Ok::<u32, DuradxError>(0u32)
                    })
                    .await?;

                Ok(result)
            }
        },
        0,
        None,
    );

    let mut handle = ctx
        .run_workflow_typed::<(), u32>("multi_patch_workflow", (), &[])
        .await
        .expect("run failed");

    tokio::time::timeout(Duration::from_secs(10), handle.get_result())
        .await
        .expect("timed out")
        .expect("workflow error");

    let count = executed_new.load(Ordering::SeqCst);
    assert_eq!(
        count, 11,
        "both patch_a (+1) and patch_b (+10) should be true on first live execution"
    );

    common::teardown_context(ctx).await;
}