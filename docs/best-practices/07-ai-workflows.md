# AI & LLM Workflows

Build reliable AI agent pipelines with DuraDX. Every LLM call is checkpointed — if your process crashes mid-generation, completed calls are replayed from cache, not re-billed.

## Why DuraDX for AI workflows

| Problem | DuraDX Solution |
|---------|----------------|
| LLM calls are expensive | Completed steps replay from checkpoint — no re-billing |
| LLM calls are slow (10-60s) | Crash recovery resumes from last completed step |
| LLM calls fail randomly | Step retries with exponential backoff |
| Multi-step agents lose state | Every intermediate result is durably stored |
| Streaming output disappears | Durable streams survive process restart |

## LLM step with retry and fallback

```rust
use duradx::{StepConfig, RetryConfig};
use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize, Clone)]
struct LlmResponse {
    content: String,
    model: String,
    tokens_used: u32,
}

async fn ai_workflow(
    wf_ctx: duradx::WorkflowContext,
    prompt: String,
) -> Result<LlmResponse, duradx::DuradxError> {
    let llm_config = StepConfig {
        retries: RetryConfig {
            max_retries: 3,
            base_interval_ms: 1000,    // LLM rate limits need longer backoff
            max_interval_ms: 30000,
            backoff_factor: 2.0,
        },
        ..Default::default()
    };

    // Try primary model, fall back to cheaper model on failure
    let primary = wf_ctx
        .run_as_step("llm_primary", &llm_config, || {
            let prompt = prompt.clone();
            async move {
                call_openai("gpt-4o", &prompt).await
            }
        })
        .await;

    let response = match primary {
        Ok(r) => r,
        Err(_) => {
            // Fallback to cheaper/faster model
            wf_ctx
                .run_as_step("llm_fallback", &llm_config, || {
                    let prompt = prompt.clone();
                    async move {
                        call_openai("gpt-4o-mini", &prompt).await
                    }
                })
                .await?
        }
    };

    Ok(response)
}
```

## Tool-use pattern (function calling)

Implement the ReAct loop: think → act → observe → repeat.

```rust
use serde_json::Value;

async fn agent_with_tools(
    wf_ctx: duradx::WorkflowContext,
    task: String,
) -> Result<String, duradx::DuradxError> {
    let step_cfg = StepConfig {
        retries: RetryConfig {
            max_retries: 2,
            base_interval_ms: 2000,
            max_interval_ms: 30000,
            backoff_factor: 2.0,
        },
        ..Default::default()
    };

    let mut messages = vec![
        json!({"role": "system", "content": "You are a helpful assistant with tools."}),
        json!({"role": "user", "content": task}),
    ];

    // ReAct loop: up to 10 iterations
    for i in 0..10 {
        // Think: ask LLM what to do next
        let llm_response = wf_ctx
            .run_as_step(&format!("think_{i}"), &step_cfg, || {
                let msgs = messages.clone();
                async move {
                    call_llm_with_tools(&msgs).await
                }
            })
            .await?;

        // Check if LLM wants to call a tool
        if let Some(tool_call) = llm_response.get("tool_call") {
            let tool_name = tool_call["name"].as_str().unwrap_or("");
            let tool_args = &tool_call["arguments"];

            // Act: execute the tool call (durably checkpointed)
            let tool_result = wf_ctx
                .run_as_step(&format!("tool_{i}_{tool_name}"), &step_cfg, || {
                    let name = tool_name.to_string();
                    let args = tool_args.clone();
                    async move {
                        execute_tool(&name, &args).await
                    }
                })
                .await?;

            // Observe: feed result back to LLM
            messages.push(json!({
                "role": "assistant",
                "tool_calls": [tool_call]
            }));
            messages.push(json!({
                "role": "tool",
                "content": tool_result.to_string()
            }));
        } else {
            // LLM produced a final answer
            let answer = llm_response["content"]
                .as_str()
                .unwrap_or("no response")
                .to_string();
            return Ok(answer);
        }
    }

    Ok("max iterations reached".to_string())
}
```

## Streaming LLM output

Use durable streams to deliver tokens to a frontend in real-time while preserving them across crashes.

```rust
async fn streaming_workflow(
    wf_ctx: duradx::WorkflowContext,
    prompt: String,
) -> Result<String, duradx::DuradxError> {
    // Get a durable stream for this step
    let stream = wf_ctx.step_stream("generation");

    let full_response = wf_ctx
        .run_as_step("generate", &Default::default(), || {
            let prompt = prompt.clone();
            let stream = stream.clone();
            async move {
                let mut full = String::new();
                let mut token_stream = call_llm_streaming(&prompt).await?;

                while let Some(chunk) = token_stream.next().await {
                    let text = chunk?;
                    full.push_str(&text);

                    // Write each chunk to the durable stream
                    stream.write(&text).await?;
                }

                stream.close().await?;
                Ok(full)
            }
        })
        .await?;

    Ok(full_response)
}

// Consumer: read the stream from another process or the admin API
// GET /workflows/{id}/streams/{workflow_id}:generation:output
```

## Multi-agent DAG pipeline

Use DAG workflows to orchestrate multiple AI agents with dependencies.

```rust
use duradx::dag::{DagWorkflow, DagNode};

fn build_research_pipeline() -> DagWorkflow {
    DagWorkflow::new("research_pipeline")
        .add_node(DagNode::new("gather_sources", gather_sources_fn)
            .build())
        .add_node(DagNode::new("analyze_source_a", analyze_fn)
            .depends_on(vec!["gather_sources"])
            .build())
        .add_node(DagNode::new("analyze_source_b", analyze_fn)
            .depends_on(vec!["gather_sources"])
            .build())
        .add_node(DagNode::new("analyze_source_c", analyze_fn)
            .depends_on(vec!["gather_sources"])
            .build())
        .add_node(DagNode::new("synthesize", synthesize_fn)
            .depends_on(vec![
                "analyze_source_a",
                "analyze_source_b",
                "analyze_source_c",
            ])
            .build())
        .add_node(DagNode::new("review", human_review_fn)
            .depends_on(vec!["synthesize"])
            .build())
        .build()
}
```

Execution graph:

```
gather_sources
    ├── analyze_source_a ──┐
    ├── analyze_source_b ──┼── synthesize ── review (human)
    └── analyze_source_c ──┘
```

The three analysis agents run in parallel. Synthesize waits for all three. Review is a human-in-the-loop gate.

### Declarative DAG (YAML)

```yaml
name: research_pipeline
type: dag
max_parallel: 3
nodes:
  - id: gather
    type: http
    config:
      method: GET
      url: "https://api.sources.com/search?q=${input.topic}"

  - id: analyze_a
    type: llm
    depends_on: [gather]
    config:
      provider: anthropic
      model: claude-sonnet-4-20250514
      messages:
        - role: user
          content: "Analyze: ${steps.gather.output.results[0]}"

  - id: analyze_b
    type: llm
    depends_on: [gather]
    config:
      provider: anthropic
      model: claude-sonnet-4-20250514
      messages:
        - role: user
          content: "Analyze: ${steps.gather.output.results[1]}"

  - id: synthesize
    type: llm
    depends_on: [analyze_a, analyze_b]
    config:
      provider: openai
      model: gpt-4o
      messages:
        - role: user
          content: |
            Synthesize these analyses:
            A: ${steps.analyze_a.output}
            B: ${steps.analyze_b.output}

  - id: human_review
    type: approval
    depends_on: [synthesize]
    config:
      message: "Review research synthesis"
      topic: "review"
      timeout_seconds: 86400
```

## Cost control

### Per-step token tracking

```rust
let response = wf_ctx
    .run_as_step("expensive_call", &config, || async {
        let resp = call_llm(&prompt).await?;
        // Token usage is stored in the step output — checkpointed
        Ok(LlmResponse {
            content: resp.content,
            model: resp.model,
            tokens_used: resp.usage.total_tokens,
        })
    })
    .await?;

total_tokens += response.tokens_used;

// Budget check: cancel if over budget
if total_tokens > max_budget {
    return Err(anyhow::anyhow!("token budget exceeded: {total_tokens} > {max_budget}"));
}
```

### Model routing by cost tier

```rust
// Route to cheaper model for simple tasks
let model = if estimated_complexity < 0.3 {
    "gpt-4o-mini"      // $0.15 / 1M input tokens
} else {
    "gpt-4o"           // $2.50 / 1M input tokens
};

let response = wf_ctx
    .run_as_step("adaptive_llm", &config, || {
        let model = model.to_string();
        let prompt = prompt.clone();
        async move { call_openai(&model, &prompt).await }
    })
    .await?;
```

## Tips

- **Always checkpoint LLM responses** — they're expensive to regenerate
- **Use fallback models** — if GPT-4o fails, try GPT-4o-mini rather than retrying the same model
- **Set longer retry intervals for LLM steps** — rate limits need 5-30s backoff, not 100ms
- **Stream intermediate results** — users see progress while agents work
- **Limit ReAct loop iterations** — prevent infinite tool-calling loops
- **Track token usage in step output** — enables cost monitoring and budgeting
- **Use DAGs for multi-agent** — DuraDX handles parallelism and dependency ordering

## See also

- [Workflow Patterns](02-workflow-patterns.md) — DAG and fan-out patterns
- [Human-in-the-Loop](03-human-in-the-loop.md) — Adding human review to AI pipelines
- [Error Handling](04-error-handling.md) — Retry and fallback configuration
