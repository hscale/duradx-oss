# Streams

Reference for durable append-only streams in `duradx-rust`.

## Overview

Streams provide an ordered, append-only data channel backed by the system database. Workflows can write values to a stream, and any workflow or external client can read them. Streams are durable -- all written values survive process restarts and are available for replay.

Each stream is identified by the workflow ID that owns it. A workflow can have one stream, and values are ordered by a monotonically increasing sequence number.

Key properties:

- **Append-only** -- values are inserted in order and cannot be modified or deleted.
- **Durable** -- all writes are checkpointed to the system database.
- **Multi-reader** -- any workflow or external `Client` can read a stream by workflow ID.
- **Closeable** -- a stream can be explicitly closed, signalling that no more values will be written.

## Writing to a Stream

### write_stream

Append a value to the current workflow's stream:

```rust
wf_ctx.write_stream("processing item 1").await?;
wf_ctx.write_stream("processing item 2").await?;
wf_ctx.write_stream("done").await?;
```

Parameters:

| Parameter | Type | Description |
|-----------|------|-------------|
| `value` | `V: Serialize + Send` | The value to append. Serialized to JSON internally. |

Behavior:

1. Increments the step counter and checks for a recorded checkpoint.
2. If already written (replay), returns `Ok(())` without re-writing.
3. Otherwise, atomically inserts the value into `duradx.workflow_stream` and records the operation checkpoint.
4. Returns `DuradxError::StepExecution` if called from inside a step.

Each write is assigned a monotonically increasing sequence number within the stream.

### close_stream

Close the current workflow's stream, signalling no more values will be written:

```rust
wf_ctx.close_stream().await?;
```

After closing:

- Further `write_stream` calls will fail.
- Readers polling the stream will see the closed flag and stop waiting for new values.

Close is also checkpointed -- on replay, the stream remains closed.

## Reading a Stream

### read_stream (snapshot)

Read all values currently in a stream:

```rust
let values: Vec<StreamValue<String>> = wf_ctx.read_stream("target-workflow-id").await?;
for v in &values {
    println!("seq={} value={}", v.sequence, v.value);
}
```

Parameters:

| Parameter | Type | Description |
|-----------|------|-------------|
| `workflow_id` | `&str` | ID of the workflow whose stream to read. |

Returns a `Vec<StreamValue<V>>` containing all values written so far, ordered by sequence number. This is a point-in-time snapshot -- it does not wait for new values.

### read_stream_async (live tail)

Subscribe to a stream and receive values as they are written:

```rust
let mut receiver = wf_ctx.read_stream_async::<String>("target-workflow-id");

while let Some(value) = receiver.recv().await {
    println!("Received: seq={} value={}", value.sequence, value.value);
}
// Channel closes when the stream is closed by the writer
```

Returns an async channel receiver that yields `StreamValue<V>` items. The channel:

- First replays all existing values in order.
- Then delivers new values as they are written.
- Closes when the stream is closed by the writer or when the workflow is cancelled.

## StreamValue

The wrapper struct for stream entries:

```rust
pub struct StreamValue<V> {
    pub sequence: i64,
    pub value: V,
}
```

| Field | Type | Description |
|-------|------|-------------|
| `sequence` | `i64` | Monotonically increasing sequence number within the stream. Starts at 1. |
| `value` | `V` | The deserialized value. |

## Reading from External Client

The external `Client` can also read streams without running the duradx runtime:

```rust
let client = Client::new(config).await?;

// Snapshot read
let values: Vec<StreamValue<String>> = client.read_stream("workflow-id").await?;

// Live tail
let mut receiver = client.read_stream_async::<String>("workflow-id");
while let Some(value) = receiver.recv().await {
    println!("{:?}", value);
}
```

See the [Client](client.md) reference for details.

## Database Table

Stream data is stored in the `duradx.workflow_stream` table:

| Column | Type | Description |
|--------|------|-------------|
| `workflow_id` | `TEXT` | Owning workflow ID. |
| `seq` | `BIGINT` | Sequence number within the stream. |
| `value` | `TEXT` | JSON-serialized value. |
| `closed` | `BOOLEAN` | Whether the stream has been closed. |
| `created_at` | `BIGINT` | Insertion timestamp (epoch ms). |

The table is indexed by `(workflow_id, seq)` for efficient ordered reads.

## Patterns

### Progress Reporting

Use a stream to report workflow progress to an external observer:

```rust
// Inside the workflow
for (i, item) in items.iter().enumerate() {
    wf_ctx.run_as_step(&format!("process_{i}"), &cfg, || async {
        process(item).await
    }).await?;
    wf_ctx.write_stream(format!("Completed {}/{}", i + 1, items.len())).await?;
}
wf_ctx.close_stream().await?;

// External observer
let mut rx = client.read_stream_async::<String>("workflow-id");
while let Some(msg) = rx.recv().await {
    update_progress_bar(&msg.value);
}
```

### Log Streaming

Stream structured log entries from a long-running workflow:

```rust
#[derive(Serialize, Deserialize)]
struct LogEntry {
    level: String,
    message: String,
    timestamp: i64,
}

wf_ctx.write_stream(LogEntry {
    level: "INFO".into(),
    message: "Starting batch import".into(),
    timestamp: now_ms(),
}).await?;
```

### Pipeline Stages

Chain workflows where one writes to a stream and another reads it:

```rust
// Producer workflow
for record in records {
    let processed = wf_ctx.run_as_step("transform", &cfg, || async {
        transform(record).await
    }).await?;
    wf_ctx.write_stream(processed).await?;
}
wf_ctx.close_stream().await?;

// Consumer workflow
let mut rx = wf_ctx.read_stream_async::<ProcessedRecord>("producer-workflow-id");
while let Some(item) = rx.recv().await {
    wf_ctx.run_as_step(&format!("load_{}", item.sequence), &cfg, || async {
        load_to_warehouse(&item.value).await
    }).await?;
}
```

## Step Output Streaming

In addition to workflow-level streams, DuraDX provides `StepOutputStream` for streaming output scoped to individual workflow steps. This is useful for scenarios like LLM token streaming, where each step produces incremental output that observers need to consume in real time.

### step_stream

Create a `StepOutputStream` scoped to a step name:

```rust
let stream = wf_ctx.step_stream("generate").await?;
```

The returned `StepOutputStream` provides:

| Method | Description |
|--------|-------------|
| `append(value)` | Append a serialized value to the step's output stream. |
| `close()` | Close the stream, signalling no more values will be written. |

The stream key follows the pattern `{workflow_id}:{step_name}:output`.

### Example: LLM Token Streaming

Stream tokens from an LLM generation step so that clients can display output incrementally:

```rust
let stream = wf_ctx.step_stream("generate").await?;

let result = wf_ctx.run_as_step("generate", &StepConfig::default(), || async {
    let mut llm_response = call_llm_streaming(&prompt).await?;
    let mut full_text = String::new();
    while let Some(token) = llm_response.next_token().await? {
        full_text.push_str(&token);
        stream.append(&token).await?;
    }
    stream.close().await?;
    Ok(full_text)
}).await?;
```

External observers can read the token stream via the admin API:

```
curl "http://localhost:3001/workflows/abc-123/streams/abc-123:generate:output?offset=0&limit=100"
```

Or using the `Client` / `read_stream_async` methods with the stream key.

### Admin API Endpoint

```
GET /workflows/:workflow_id/streams/:key
```

Query parameters:

| Parameter | Type | Default | Description |
|-----------|------|---------|-------------|
| `offset` | i32 | 0 | Sequence offset to start reading from. |
| `limit` | i32 | all | Maximum number of entries to return. |

See [Admin API](admin-api.md#read-step-output-stream) for full details.

## Restrictions

- `write_stream` and `close_stream` must be called from within a workflow, not from inside a step.
- Each workflow has exactly one stream (keyed by workflow ID).
- Streams are append-only -- there is no update or delete for individual entries.
- Writing to a closed stream returns an error.
- Stream values must be `Serialize + DeserializeOwned`.

## Related

- [Workflows](workflows.md) -- workflow registration and WorkflowContext
- [Communication](communication.md) -- for point-to-point messaging (send/recv) and key-value events
- [Client](client.md) -- external client stream reading
- [Steps](steps.md) -- step execution (streams cannot be written from inside steps)