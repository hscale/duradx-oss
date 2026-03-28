// PgListener-based notification listener.
//
// Ported from Go system_database.go notificationListenerLoop / notificationPollerLoop.
// Uses sqlx::postgres::PgListener to LISTEN on two Postgres channels:
//   - `duradx_notifications_channel` — wakes workflows waiting for messages
//   - `duradx_workflow_events_channel` — wakes workflows waiting for events
//
// When a notification arrives, the listener looks up the workflow ID (payload)
// in a shared map and broadcasts to any waiters. If the connection drops,
// it re-acquires and signals all waiters to re-poll the database.

use crate::error::Result;
use sqlx::postgres::PgListener;
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{broadcast, Notify, RwLock};
use tracing::{debug, error, warn};

// ---------------------------------------------------------------------------
// Channel names (must match the Postgres trigger channel names in migrations)
// ---------------------------------------------------------------------------

const DURADX_NOTIFICATIONS_CHANNEL: &str = "duradx_notifications_channel";
const DURADX_WORKFLOW_EVENTS_CHANNEL: &str = "duradx_workflow_events_channel";

// ---------------------------------------------------------------------------
// Waiter registry
// ---------------------------------------------------------------------------

/// A broadcast-style notifier for a single workflow ID.
/// Waiters subscribe via `notified()` on the inner `Notify`.
type WaiterMap = Arc<RwLock<HashMap<String, Arc<Notify>>>>;

/// Shared state for the notification listener, used by both the listener
/// loop and the workflow engine to register/unregister interest.
#[derive(Clone)]
pub struct NotificationHub {
    /// Waiters for workflow notifications (messages).
    notifications: WaiterMap,
    /// Waiters for workflow events (set_event / get_event).
    events: WaiterMap,
    /// Broadcast channel used to tell all waiters to re-poll after reconnect.
    repoll_tx: broadcast::Sender<()>,
}

impl NotificationHub {
    pub fn new() -> Self {
        let (repoll_tx, _) = broadcast::channel(16);
        Self {
            notifications: Arc::new(RwLock::new(HashMap::new())),
            events: Arc::new(RwLock::new(HashMap::new())),
            repoll_tx,
        }
    }

    // -- Registration API used by the workflow engine --

    /// Register interest in notifications for a workflow ID.
    /// Returns an `Arc<Notify>` that will be notified when a Postgres
    /// NOTIFY arrives with this workflow ID as payload.
    pub async fn register_notification_waiter(&self, workflow_id: &str) -> Arc<Notify> {
        let mut map = self.notifications.write().await;
        let notify = map
            .entry(workflow_id.to_string())
            .or_insert_with(|| Arc::new(Notify::new()))
            .clone();
        notify
    }

    /// Unregister a notification waiter.
    pub async fn unregister_notification_waiter(&self, workflow_id: &str) {
        let mut map = self.notifications.write().await;
        map.remove(workflow_id);
    }

    /// Register interest in events for a workflow ID.
    pub async fn register_event_waiter(&self, workflow_id: &str) -> Arc<Notify> {
        let mut map = self.events.write().await;
        let notify = map
            .entry(workflow_id.to_string())
            .or_insert_with(|| Arc::new(Notify::new()))
            .clone();
        notify
    }

    /// Unregister an event waiter.
    pub async fn unregister_event_waiter(&self, workflow_id: &str) {
        let mut map = self.events.write().await;
        map.remove(workflow_id);
    }

    /// Subscribe to the repoll broadcast. Callers should re-check the database
    /// whenever a message is received, in case a notification was missed
    /// during a connection drop.
    pub fn subscribe_repoll(&self) -> broadcast::Receiver<()> {
        self.repoll_tx.subscribe()
    }

    // -- Internal dispatch --

    async fn dispatch_notification(&self, workflow_id: &str) {
        let map = self.notifications.read().await;
        if let Some(notify) = map.get(workflow_id) {
            notify.notify_waiters();
        }
    }

    async fn dispatch_event(&self, workflow_id: &str) {
        let map = self.events.read().await;
        if let Some(notify) = map.get(workflow_id) {
            notify.notify_waiters();
        }
    }

    fn signal_repoll(&self) {
        // Ignore send errors (no active receivers is fine).
        let _ = self.repoll_tx.send(());
    }
}

// ---------------------------------------------------------------------------
// Listener loop
// ---------------------------------------------------------------------------

/// Start the PgListener loop as a background tokio task.
///
/// The returned `tokio::task::JoinHandle` can be used to await graceful
/// shutdown (triggered by dropping the `CancellationToken` or cancelling
/// the provided token).
///
/// # Arguments
/// * `pool` — the sqlx PgPool to acquire a listener connection from.
/// * `hub` — shared `NotificationHub` for dispatching to waiters.
/// * `cancel` — a `tokio_util::sync::CancellationToken` for graceful shutdown.
pub fn spawn_listener(
    pool: PgPool,
    hub: NotificationHub,
    cancel: tokio_util::sync::CancellationToken,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        if let Err(e) = listener_loop(&pool, &hub, &cancel).await {
            error!(error = %e, "notification listener loop terminated with error");
        }
        debug!("notification listener loop exiting");
    })
}

async fn listener_loop(
    pool: &PgPool,
    hub: &NotificationHub,
    cancel: &tokio_util::sync::CancellationToken,
) -> Result<()> {
    let mut retry_attempt: u32 = 0;

    loop {
        // Attempt to create and subscribe
        let listener_result = create_listener(pool).await;
        let mut listener = match listener_result {
            Ok(l) => {
                retry_attempt = 0;
                l
            }
            Err(e) => {
                if cancel.is_cancelled() {
                    return Ok(());
                }
                warn!(
                    error = %e,
                    attempt = retry_attempt,
                    "failed to create PgListener, retrying"
                );
                let backoff = backoff_with_jitter(retry_attempt);
                tokio::select! {
                    _ = tokio::time::sleep(backoff) => {}
                    _ = cancel.cancelled() => return Ok(()),
                }
                retry_attempt += 1;
                continue;
            }
        };

        debug!("notification listener connected and subscribed");

        // Main receive loop
        loop {
            tokio::select! {
                notification = listener.recv() => {
                    match notification {
                        Ok(n) => {
                            if retry_attempt > 0 {
                                retry_attempt = retry_attempt.saturating_sub(1);
                            }
                            match n.channel() {
                                DURADX_NOTIFICATIONS_CHANNEL => {
                                    hub.dispatch_notification(n.payload()).await;
                                }
                                DURADX_WORKFLOW_EVENTS_CHANNEL => {
                                    hub.dispatch_event(n.payload()).await;
                                }
                                other => {
                                    warn!(channel = other, "unexpected notification channel");
                                }
                            }
                        }
                        Err(e) => {
                            if cancel.is_cancelled() {
                                return Ok(());
                            }
                            // Connection lost — signal repoll and break to reconnect
                            warn!(error = %e, "notification listener error, reconnecting");
                            hub.signal_repoll();
                            let backoff = backoff_with_jitter(retry_attempt);
                            tokio::select! {
                                _ = tokio::time::sleep(backoff) => {}
                                _ = cancel.cancelled() => return Ok(()),
                            }
                            retry_attempt += 1;
                            break; // break inner loop to reconnect
                        }
                    }
                }
                _ = cancel.cancelled() => {
                    debug!("notification listener cancelled");
                    return Ok(());
                }
            }
        }
    }
}

async fn create_listener(pool: &PgPool) -> std::result::Result<PgListener, sqlx::Error> {
    let mut listener = PgListener::connect_with(pool).await?;
    listener
        .listen_all([DURADX_NOTIFICATIONS_CHANNEL, DURADX_WORKFLOW_EVENTS_CHANNEL])
        .await?;
    Ok(listener)
}

// ---------------------------------------------------------------------------
// Poller fallback (for environments without LISTEN/NOTIFY, e.g. CockroachDB)
// ---------------------------------------------------------------------------

/// Start a polling-based fallback that periodically signals all waiters
/// to re-check the database.
///
/// This is used when the database does not support LISTEN/NOTIFY
/// (e.g., CockroachDB).
pub fn spawn_poller(
    hub: NotificationHub,
    interval: std::time::Duration,
    cancel: tokio_util::sync::CancellationToken,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        debug!("notification poller loop starting (interval={:?})", interval);
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            tokio::select! {
                _ = ticker.tick() => {
                    hub.signal_repoll();
                }
                _ = cancel.cancelled() => {
                    debug!("notification poller exiting (cancelled)");
                    return;
                }
            }
        }
    })
}

// ---------------------------------------------------------------------------
// Backoff helper
// ---------------------------------------------------------------------------

fn backoff_with_jitter(attempt: u32) -> std::time::Duration {
    use std::time::Duration;

    let base_ms: u64 = 100;
    let max_ms: u64 = 10_000;
    let exponential = base_ms.saturating_mul(1u64.wrapping_shl(attempt.min(10)));
    let capped = exponential.min(max_ms);
    // Simple jitter: random-ish via wrapping arithmetic on the attempt counter
    let jitter = (attempt as u64).wrapping_mul(37) % (capped / 2 + 1);
    Duration::from_millis(capped + jitter)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_backoff_bounded() {
        for attempt in 0..20 {
            let d = backoff_with_jitter(attempt);
            assert!(d.as_millis() <= 15_000, "backoff too large at attempt {attempt}");
        }
    }

    #[tokio::test]
    async fn test_hub_register_unregister() {
        let hub = NotificationHub::new();

        let notify = hub.register_notification_waiter("wf-1").await;
        // Dispatching should wake the notifier
        hub.dispatch_notification("wf-1").await;
        // notify_waiters is idempotent, should not block
        notify.notify_waiters();

        hub.unregister_notification_waiter("wf-1").await;

        // After unregister, dispatch should be a no-op (no panic)
        hub.dispatch_notification("wf-1").await;
    }

    #[tokio::test]
    async fn test_hub_event_waiter() {
        let hub = NotificationHub::new();

        let _notify = hub.register_event_waiter("wf-2").await;
        hub.dispatch_event("wf-2").await;
        hub.unregister_event_waiter("wf-2").await;
        hub.dispatch_event("wf-2").await;
    }

    #[test]
    fn test_repoll_no_receivers() {
        let hub = NotificationHub::new();
        // Should not panic even without receivers
        hub.signal_repoll();
    }
}