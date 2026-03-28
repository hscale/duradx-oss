# DuraDX Best Practices

A comprehensive guide for building production applications with DuraDX as your core workflow engine.

## Reading Order

| # | Guide | What You'll Learn |
|---|-------|-------------------|
| 1 | [Project Setup](01-project-setup.md) | Scaffold your app, pick a database, configure DuraDX |
| 2 | [Workflow Patterns](02-workflow-patterns.md) | Sequential, saga, fan-out, DAG, scheduled workflows |
| 3 | [Human-in-the-Loop](03-human-in-the-loop.md) | Approval gates, external signals, escalation chains |
| 4 | [Error Handling](04-error-handling.md) | Retries, resilience, determinism rules, dead letter queue |
| 5 | [Testing](05-testing.md) | Unit tests, replay, integration tests, CI setup |
| 6 | [Queues & Scaling](06-queues-and-scaling.md) | Concurrency, partitioning, deployment, monitoring |
| 7 | [AI Workflows](07-ai-workflows.md) | LLM steps, tool-use, streaming, multi-agent DAG |
| 8 | [Distributed Workers](08-distributed-workers.md) | Worker registration, step leases, multi-machine scaling |

## Quick Reference

- [API Reference](../admin-api.md) — HTTP endpoints
- [Configuration](../configuration.md) — All config options
- [CLI Tool](../cli.md) — Command-line reference
- [Operations](../operations.md) — Production runbooks

## Examples

| Example | Pattern | File |
|---------|---------|------|
| Expense Approval | Human-in-the-loop with escalation | [examples/expense-approval.rs](examples/expense-approval.rs) |
| ETL Pipeline | Fan-out/fan-in with error handling | [examples/etl-pipeline.rs](examples/etl-pipeline.rs) |
