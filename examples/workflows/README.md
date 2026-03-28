# DuraDX Workflow Examples

Real-world declarative workflow examples demonstrating common enterprise patterns.

## Examples

### Event-Driven Workflows

| File | Description | Use Case |
|------|-------------|----------|
| [order-processing.yaml](order-processing.yaml) | E-commerce order processing | Inventory check, payment, fulfillment |
| [user-onboarding.yaml](user-onboarding.yaml) | User registration flow | Account creation, verification, trial setup |
| [data-pipeline-etl.yaml](data-pipeline-etl.yaml) | ETL data pipeline | Extract from multiple sources, transform, load to warehouse |
| [ci-cd-deployment.yaml](ci-cd-deployment.yaml) | CI/CD deployment pipeline | Build, test, staging, production deployment |
| [invoice-processing.json](invoice-processing.json) | Invoice processing (JSON) | OCR extraction, validation, approval routing, payment |
| [incident-response.yaml](incident-response.yaml) | Incident response automation | Alert classification, paging, escalation, diagnostics |

### Scheduled Workflows

| File | Cron | Description |
|------|------|-------------|
| [scheduled-daily-report.yaml](scheduled-daily-report.yaml) | `0 8 * * *` | Daily report generation and distribution |
| [scheduled-cleanup.yaml](scheduled-cleanup.yaml) | `0 3 * * *` | Database cleanup, archival, vacuum |
| [scheduled-health-check.yaml](scheduled-health-check.yaml) | `*/5 * * * *` | Periodic health checks and alerting |

## Quick Start

### Validate a workflow

```bash
duradx workflow validate --file examples/workflows/order-processing.yaml
```

### Run a workflow manually

```bash
# Order processing
duradx workflow run --file examples/workflows/order-processing.yaml \
  --input '{"order_id": "ORD-12345", "customer_id": "CUST-001", "items": [{"sku": "PROD-A", "qty": 2}]}'

# Health check
duradx workflow run --file examples/workflows/scheduled-health-check.yaml \
  --input '{"check_type": "full"}'
```

### Schedule workflows programmatically

```rust
use duradx::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let config = Config::new("my-app", "postgres://...");
    let ctx = DuradxContext::new(config).await?;

    // Load declarative workflows
    ctx.load_declarative_workflows_from_dir("examples/workflows/")?;

    // Schedule workflows with cron expressions
    ctx.schedule_workflow("health_check", "*/5 * * * *").await?;      // Every 5 minutes
    ctx.schedule_workflow("daily_report", "0 8 * * *").await?;        // Daily at 08:00
    ctx.schedule_workflow("scheduled_cleanup", "0 3 * * *").await?;   // Daily at 03:00

    ctx.launch().await?;

    // Keep running
    tokio::signal::ctrl_c().await?;
    ctx.shutdown().await;
    Ok(())
}
```

## Scheduler Features

DuraDX includes a built-in scheduler similar to Temporal's schedules:

| Feature | Description |
|---------|-------------|
| **Cron expressions** | Standard 5-field cron syntax |
| **Durable** | Survives process restarts |
| **Missed executions** | Catches up on startup |
| **Deduplication** | Database-backed, no duplicate firings |

### Common Cron Patterns

| Expression | Schedule |
|------------|----------|
| `* * * * *` | Every minute |
| `*/5 * * * *` | Every 5 minutes |
| `0 * * * *` | Every hour |
| `0 8 * * *` | Daily at 08:00 |
| `0 0 * * 1` | Weekly on Monday |
| `0 9 1 * *` | Monthly on 1st at 09:00 |
| `30 2 * * 0,6` | Sat/Sun at 02:30 |

## Features Demonstrated

### Step Types

- **http** - External API calls with retry and timeout
- **transform** - Data transformation and mapping
- **condition** - Branching logic
- **parallel** - Concurrent execution
- **loop** - Iterate over collections
- **sleep** - Durable delays (survives restarts)
- **log** - Structured logging
- **workflow** - Child workflow invocation

### Expression Syntax

```yaml
# Access input
"${input.order_id}"

# Access step outputs
"${steps.create_order.id}"

# Access parallel step outputs
"${steps.extract_data.extract_salesforce.records}"

# Access loop context
"${loop.item.email}"

# Access environment variables
"${env.API_KEY}"
```

### Retry Configuration

```yaml
retry:
  max_retries: 3
  base_interval_ms: 1000
  backoff_factor: 2.0
  max_interval_ms: 30000
```

### Timeout Configuration

```yaml
timeout_ms: 30000  # 30 seconds
```

## Environment Variables

These examples expect the following environment variables:

| Variable | Description |
|----------|-------------|
| `DURADX_DATABASE_URL` | PostgreSQL connection string |
| `API_KEY` | Generic API key |
| `STRIPE_SECRET_KEY` | Stripe API key |
| `SENDGRID_API_KEY` | SendGrid email API key |
| `SLACK_WEBHOOK_URL` | Slack incoming webhook |
| `GITHUB_TOKEN` | GitHub API token |
| `PAGERDUTY_API_KEY` | PagerDuty API token |
| `HEALTH_CHECK_TOKEN` | Health check endpoint token |

## Customization

These examples use placeholder URLs (`https://api.example.com/...`). Replace them with your actual service endpoints.

## Documentation

See [docs/declarative-workflows.md](../../docs/declarative-workflows.md) for the complete reference.
See [docs/scheduler.md](../../docs/scheduler.md) for scheduler documentation.