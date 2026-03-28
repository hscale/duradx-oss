// SQLite integration tests.
//
// These tests use an in-memory SQLite database — no external service required.
// Run with: cargo test --features sqlite --test sqlite_integration

#![cfg(feature = "sqlite")]

use duradx::db::backend::DatabaseBackend;
use duradx::db::backends::sqlite::SqliteBackend;
use duradx::db::queries::notification::{
    CheckNotificationExistsInput, ConsumeNotificationInput, GetEventInput, SendNotificationInput,
    SetEventInput,
};
use duradx::db::queries::operation::{CheckOperationExecutionInput, RecordOperationResultInput};
use duradx::db::queries::queue::{DequeueWorkflowsInput, QueueConfig};
use duradx::db::queries::workflow::{
    InsertWorkflowInput, ListWorkflowsInput, UpdateWorkflowOutcomeInput,
};
use duradx::workflow::{WorkflowStatus, WorkflowStatusType};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

async fn make_backend() -> SqliteBackend {
    let backend = SqliteBackend::new("sqlite::memory:", "duradx")
        .await
        .expect("failed to create sqlite backend");
    backend.migrate().await.expect("migrations failed");
    backend
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn make_workflow_status(id: &str, name: &str) -> WorkflowStatus {
    WorkflowStatus {
        id: id.to_string(),
        status: WorkflowStatusType::PENDING.to_string(),
        name: name.to_string(),
        authenticated_user: None,
        assumed_role: None,
        authenticated_roles: None,
        request: None,
        output: None,
        error: None,
        executor_id: Some("test-executor".to_string()),
        created_at: now_ms(),
        updated_at: now_ms(),
        application_version: Some("1.0.0".to_string()),
        application_id: None,
        class_name: None,
        config_name: None,
        recovery_attempts: 0,
        queue_name: Some("default".to_string()),
        workflow_timeout_ms: None,
        workflow_deadline_epoch_ms: None,
        inputs: None,
        started_at_epoch_ms: None,
        deduplication_id: None,
        priority: 0,
        queue_partition_key: None,
        forked_from: None,
        parent_workflow_id: None,
    }
}

fn make_insert_input(id: &str, name: &str) -> InsertWorkflowInput {
    InsertWorkflowInput {
        status: make_workflow_status(id, name),
        max_retries: 3,
        owner_xid: None,
        increment_attempts: false,
    }
}

// ---------------------------------------------------------------------------
// T9.2: connect + migrate + verify tables exist
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_migrate_creates_tables() {
    let backend = make_backend().await;

    // Verify by inserting and reading back a workflow — if tables don't exist,
    // this would fail with "no such table".
    let result = backend
        .insert_workflow_status(make_insert_input("wf-migrate-check", "migrate_check"))
        .await
        .expect("insert after migrate should succeed — tables must exist");

    assert_eq!(result.name, "migrate_check");

    // Calling migrate() again should be idempotent.
    backend.migrate().await.expect("second migrate() call should be idempotent");
}

// ---------------------------------------------------------------------------
// T9.3: insert workflow, update outcome, get status type
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_insert_workflow_and_update_outcome() {
    let backend = make_backend().await;
    let wf_id = "wf-test-001";

    let result = backend
        .insert_workflow_status(make_insert_input(wf_id, "test_workflow"))
        .await
        .expect("insert_workflow_status failed");

    assert_eq!(result.name, "test_workflow");

    let status_type = backend
        .get_workflow_status_type(wf_id)
        .await
        .expect("get_workflow_status_type failed");
    assert_eq!(
        status_type,
        Some(WorkflowStatusType::Pending),
        "expected PENDING after insert"
    );

    backend
        .update_workflow_outcome(&UpdateWorkflowOutcomeInput {
            workflow_id: wf_id.to_string(),
            status: WorkflowStatusType::SUCCESS.to_string(),
            output: Some(r#""done""#.to_string()),
            error: None,
        })
        .await
        .expect("update_workflow_outcome failed");

    let status_type = backend
        .get_workflow_status_type(wf_id)
        .await
        .expect("get_workflow_status_type failed after update");
    assert_eq!(
        status_type,
        Some(WorkflowStatusType::Success),
        "expected SUCCESS after update"
    );

    let mut list_input = ListWorkflowsInput::default();
    list_input.workflow_ids = vec![wf_id.to_string()];
    list_input.limit = Some(10);

    let workflows = backend
        .list_workflows(&list_input)
        .await
        .expect("list_workflows failed");

    assert_eq!(workflows.len(), 1);
    assert_eq!(workflows[0].id, wf_id);
    assert_eq!(workflows[0].status, WorkflowStatusType::SUCCESS);
}

// ---------------------------------------------------------------------------
// T9.4: step checkpoint write + read
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_step_checkpoint_write_and_read() {
    let backend = make_backend().await;
    let wf_id = "wf-test-002";

    backend
        .insert_workflow_status(make_insert_input(wf_id, "step_test_workflow"))
        .await
        .expect("insert failed");

    backend
        .record_operation_result(&RecordOperationResultInput {
            workflow_id: wf_id.to_string(),
            step_id: 1,
            step_name: "compute_sum".to_string(),
            output: Some(r#"42"#.to_string()),
            error: None,
            started_at_epoch_ms: now_ms(),
            completed_at_epoch_ms: now_ms(),
        })
        .await
        .expect("record_operation_result failed");

    let recorded = backend
        .check_operation_execution(&CheckOperationExecutionInput {
            workflow_id: wf_id.to_string(),
            step_id: 1,
            step_name: "compute_sum".to_string(),
        })
        .await
        .expect("check_operation_execution failed");

    assert!(recorded.is_some(), "step checkpoint should exist");
    let recorded = recorded.unwrap();
    assert_eq!(recorded.output, Some(r#"42"#.to_string()));
    assert!(recorded.error.is_none());

    // Duplicate insert should be idempotent.
    backend
        .record_operation_result(&RecordOperationResultInput {
            workflow_id: wf_id.to_string(),
            step_id: 1,
            step_name: "compute_sum".to_string(),
            output: Some(r#"999"#.to_string()),
            error: None,
            started_at_epoch_ms: now_ms(),
            completed_at_epoch_ms: now_ms(),
        })
        .await
        .expect("duplicate record_operation_result should not fail");

    let recorded2 = backend
        .check_operation_execution(&CheckOperationExecutionInput {
            workflow_id: wf_id.to_string(),
            step_id: 1,
            step_name: "compute_sum".to_string(),
        })
        .await
        .expect("second check failed")
        .expect("step should still exist");

    assert_eq!(
        recorded2.output,
        Some(r#"42"#.to_string()),
        "idempotent insert: output should not change"
    );
}

// ---------------------------------------------------------------------------
// T9.5: dequeue workflow round trip
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_dequeue_workflow_round_trip() {
    let backend = make_backend().await;
    let wf_id = "wf-test-003";

    let mut input = make_insert_input(wf_id, "queued_workflow");
    input.status.queue_name = Some("myqueue".to_string());
    backend
        .insert_workflow_status(input)
        .await
        .expect("insert failed");

    let dequeued = backend
        .dequeue_workflows(&DequeueWorkflowsInput {
            queue: QueueConfig {
                name: "myqueue".to_string(),
                worker_concurrency: Some(1),
                global_concurrency: None,
                priority_enabled: false,
                rate_limit: None,
                max_tasks_per_iteration: 10,
                partition_queue: false,
            },
            executor_id: "test-executor".to_string(),
            application_version: "1.0.0".to_string(),
            queue_partition_key: None,
        })
        .await
        .expect("dequeue_workflows failed");

    assert_eq!(dequeued.len(), 1, "expected 1 dequeued workflow");
    assert_eq!(dequeued[0].id, wf_id);
    assert_eq!(dequeued[0].name, "queued_workflow");

    // After dequeue the status is "RUNNING" — verify via list_workflows.
    let mut list_input = ListWorkflowsInput::default();
    list_input.workflow_ids = vec![wf_id.to_string()];
    list_input.limit = Some(1);

    let workflows = backend
        .list_workflows(&list_input)
        .await
        .expect("list_workflows failed after dequeue");

    assert_eq!(workflows.len(), 1);
    assert_eq!(
        workflows[0].status, "RUNNING",
        "expected RUNNING after dequeue"
    );

    backend
        .clear_queue_assignment(wf_id)
        .await
        .expect("clear_queue_assignment failed");

    let status_type2 = backend
        .get_workflow_status_type(wf_id)
        .await
        .expect("get status failed after clear")
        .expect("workflow should still exist");
    assert_eq!(
        status_type2,
        WorkflowStatusType::Pending,
        "expected PENDING after clear_queue_assignment"
    );
}

// ---------------------------------------------------------------------------
// cancel + resume round trip
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_cancel_and_resume_workflow() {
    let backend = make_backend().await;
    let wf_id = "wf-test-004";

    backend
        .insert_workflow_status(make_insert_input(wf_id, "cancellable_workflow"))
        .await
        .expect("insert failed");

    backend
        .cancel_workflow(wf_id)
        .await
        .expect("cancel_workflow failed");

    let status = backend
        .get_workflow_status_type(wf_id)
        .await
        .expect("get status failed")
        .expect("workflow should exist");
    assert_eq!(status, WorkflowStatusType::Cancelled);

    backend
        .resume_workflow(wf_id)
        .await
        .expect("resume_workflow failed");

    let status2 = backend
        .get_workflow_status_type(wf_id)
        .await
        .expect("get status failed after resume")
        .expect("workflow should exist");
    assert_eq!(status2, WorkflowStatusType::Pending);
}

// ---------------------------------------------------------------------------
// notification send + consume
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_send_and_consume_notification() {
    let backend = make_backend().await;

    backend
        .send_notification(&SendNotificationInput {
            destination_id: "workflow-abc".to_string(),
            topic: "my-topic".to_string(),
            message: Some(r#""hello""#.to_string()),
        })
        .await
        .expect("send_notification failed");

    let exists = backend
        .check_notification_exists(&CheckNotificationExistsInput {
            destination_id: "workflow-abc".to_string(),
            topic: "my-topic".to_string(),
        })
        .await
        .expect("check_notification_exists failed");
    assert!(exists, "notification should exist after send");

    let payload = backend
        .consume_notification(&ConsumeNotificationInput {
            destination_id: "workflow-abc".to_string(),
            topic: "my-topic".to_string(),
        })
        .await
        .expect("consume_notification failed");
    assert_eq!(payload, Some(r#""hello""#.to_string()));

    let exists2 = backend
        .check_notification_exists(&CheckNotificationExistsInput {
            destination_id: "workflow-abc".to_string(),
            topic: "my-topic".to_string(),
        })
        .await
        .expect("check after consume failed");
    assert!(!exists2, "notification should be gone after consume");
}

// ---------------------------------------------------------------------------
// set + get event
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_set_and_get_event() {
    let backend = make_backend().await;

    backend
        .set_event(&SetEventInput {
            workflow_id: "wf-event-test".to_string(),
            function_id: 0,
            key: "user-confirmed".to_string(),
            value: Some(r#"true"#.to_string()),
        })
        .await
        .expect("set_event failed");

    let value = backend
        .get_event(&GetEventInput {
            workflow_id: "wf-event-test".to_string(),
            key: "user-confirmed".to_string(),
        })
        .await
        .expect("get_event failed");

    assert_eq!(value, Some(r#"true"#.to_string()));

    backend
        .set_event(&SetEventInput {
            workflow_id: "wf-event-test".to_string(),
            function_id: 0,
            key: "user-confirmed".to_string(),
            value: Some(r#"false"#.to_string()),
        })
        .await
        .expect("set_event overwrite failed");

    let value2 = backend
        .get_event(&GetEventInput {
            workflow_id: "wf-event-test".to_string(),
            key: "user-confirmed".to_string(),
        })
        .await
        .expect("get_event after overwrite failed");

    assert_eq!(value2, Some(r#"false"#.to_string()));
}