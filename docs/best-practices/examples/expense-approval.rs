//! Expense Approval Workflow — Human-in-the-Loop Example
//!
//! Flow: Employee submits expense → Manager approval (24h timeout)
//!       → If timeout: VP approval (48h) → If timeout: auto-reject
//!
//! External systems approve via: POST /workflows/{id}/send
//! Body: {"approved": true, "approver": "alice@company.com"}
//! Topic: "approval"

use duradx::{Config, DuradxContext, WorkflowContext, DuradxError, WorkflowOption};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Debug)]
struct ExpenseRequest {
    employee: String,
    amount: f64,
    description: String,
    receipt_url: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct ApprovalDecision {
    approved: bool,
    approver: String,
    comment: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct ExpenseResult {
    status: String, // "approved", "rejected", "auto_rejected"
    approver: Option<String>,
    comment: Option<String>,
}

async fn expense_approval_workflow(
    wf_ctx: WorkflowContext,
    request: ExpenseRequest,
) -> Result<ExpenseResult, DuradxError> {
    // Step 1: Validate the expense request
    let validated = wf_ctx
        .run_as_step("validate", &Default::default(), || {
            let req = request.clone();
            async move {
                if req.amount <= 0.0 {
                    return Err(anyhow::anyhow!("Invalid amount: {}", req.amount));
                }
                if req.description.is_empty() {
                    return Err(anyhow::anyhow!("Description required"));
                }
                Ok(req)
            }
        })
        .await?;

    // Step 2: Auto-approve small expenses
    if validated.amount < 50.0 {
        return Ok(ExpenseResult {
            status: "approved".to_string(),
            approver: Some("auto-policy".to_string()),
            comment: Some("Auto-approved: under $50 threshold".to_string()),
        });
    }

    // Step 3: Notify manager and publish approval URL
    wf_ctx
        .run_as_step("notify_manager", &Default::default(), || {
            let req = validated.clone();
            let wf_id = wf_ctx.workflow_id().to_string();
            async move {
                // In production: send Slack message, email, etc.
                // Include the workflow_id so the approval UI can send the decision
                tracing::info!(
                    workflow_id = %wf_id,
                    employee = %req.employee,
                    amount = req.amount,
                    "Expense requires manager approval"
                );
                Ok(())
            }
        })
        .await?;

    // Step 4: Wait for manager approval (24 hours)
    let manager_decision: Option<ApprovalDecision> = wf_ctx
        .recv("approval", Some(Duration::from_secs(24 * 3600)))
        .await;

    if let Some(decision) = manager_decision {
        return Ok(ExpenseResult {
            status: if decision.approved { "approved" } else { "rejected" }.to_string(),
            approver: Some(decision.approver),
            comment: decision.comment,
        });
    }

    // Step 5: Manager timed out — escalate to VP
    wf_ctx
        .run_as_step("escalate_to_vp", &Default::default(), || {
            let req = validated.clone();
            async move {
                tracing::warn!(
                    employee = %req.employee,
                    amount = req.amount,
                    "Manager timeout — escalating to VP"
                );
                // Send escalation notification
                Ok(())
            }
        })
        .await?;

    // Step 6: Wait for VP approval (48 hours)
    let vp_decision: Option<ApprovalDecision> = wf_ctx
        .recv("approval", Some(Duration::from_secs(48 * 3600)))
        .await;

    if let Some(decision) = vp_decision {
        return Ok(ExpenseResult {
            status: if decision.approved { "approved" } else { "rejected" }.to_string(),
            approver: Some(decision.approver),
            comment: decision.comment,
        });
    }

    // Step 7: VP also timed out — auto-reject
    wf_ctx
        .run_as_step("auto_reject_notify", &Default::default(), || {
            let req = validated.clone();
            async move {
                tracing::error!(
                    employee = %req.employee,
                    amount = req.amount,
                    "Both manager and VP timed out — auto-rejecting"
                );
                Ok(())
            }
        })
        .await?;

    Ok(ExpenseResult {
        status: "auto_rejected".to_string(),
        approver: None,
        comment: Some("No response from manager or VP within 72 hours".to_string()),
    })
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let db_url = std::env::var("DURADX_DATABASE_URL")
        .unwrap_or_else(|_| "sqlite://expenses.db".to_string());

    let mut config = Config::new("expense-app", &db_url);
    config.admin_server = true;
    config.admin_server_port = 3001;

    let ctx = DuradxContext::new(config).await?;

    ctx.register_workflow(
        "expense_approval",
        expense_approval_workflow,
        50,
        Some("Expense Approval"),
    );

    ctx.launch().await?;

    tracing::info!("Expense approval service running on :3001");
    tracing::info!("Submit expense:   POST /enqueue");
    tracing::info!("Approve/reject:   POST /workflows/{{id}}/send");

    // Keep running
    tokio::signal::ctrl_c().await?;
    ctx.shutdown_with_timeout(Duration::from_secs(30)).await;

    Ok(())
}

// ─── How to approve from external system ───────────────────────────
//
// curl -X POST http://localhost:3001/workflows/{workflow_id}/send \
//   -H 'Content-Type: application/json' \
//   -d '{
//     "topic": "approval",
//     "message": {
//       "approved": true,
//       "approver": "manager@company.com",
//       "comment": "Looks good"
//     }
//   }'
