//! Channel routing and fanout seam ([`Broker`]) plus the default lock-striped
//! [`InMemoryBroker`].
//!
//! All HTTP/SSE handlers talk exclusively to [`Broker`], so horizontal multi-replica fanout
//! (Redis/Valkey or NATS) can drop in without altering webhook validation, auth, or wire formats.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use bytes::Bytes;
use chrono::{DateTime, Utc};
use hallway_relay_protocol::ChannelId;
use subtle::ConstantTimeEq;
use tokio::sync::broadcast;

use crate::metrics::Metrics;

const SHARDS: usize = 64;

/// Item broadcast from webhook ingest to connected SSE subscribers.
#[derive(Clone, Debug)]
pub enum BrokerEvent {
    Notification { id: u64, payload: Bytes },
    Reconnect { reason: String },
}

/// Replay catch-up snapshot returned synchronously when an SSE client attaches.
#[derive(Debug)]
pub struct Subscription {
    pub replay: ReplayPlan,
    pub receiver: broadcast::Receiver<BrokerEvent>,
    pub guard: StreamGuard,
}

#[derive(Debug)]
pub enum ReplayPlan {
    Events(Vec<(u64, Bytes)>),
    Resync { reason: &'static str },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrokerError {
    CapacityReached,
    NotFound,
    Unauthorized,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublishOutcome {
    Delivered { id: u64, subscribers: usize },
    NotFound,
    RateLimited { retry_after_secs: u64 },
}

/// Pluggable routing & fanout backend.
pub trait Broker: Send + Sync {
    fn register(&self, id: ChannelId, stream_token_hash: [u8; 32], expires_at: DateTime<Utc>) -> Result<(), BrokerError>;
    fn renew(&self, id: ChannelId, stream_token_hash: &[u8; 32], new_expiry: DateTime<Utc>) -> Result<(), BrokerError>;
    fn remove(&self, id: ChannelId, stream_token_hash: &[u8; 32]) -> Result<(), BrokerError>;
    fn subscribe(&self, id: ChannelId, stream_token_hash: &[u8; 32], last_event_id: Option<u64>) -> Result<Subscription, BrokerError>;
    fn publish(&self, id: ChannelId, payload: Bytes) -> PublishOutcome;
    fn sweep(&self, now: DateTime<Utc>, idle_evict: Duration) -> usize;
    fn broadcast_reconnect(&self, reason: &str);
}

/// Configuration for [`InMemoryBroker`].
#[derive(Clone, Copy, Debug)]
pub struct InMemoryBrokerConfig {
    pub max_channels: usize,
    pub ring_capacity: usize,
    pub ring_max_bytes: usize,
    pub hook_rate_per_min: u32,
    pub hook_burst: u32,
}

/// 64-shard in-memory broker with bounded per-channel replay rings and token-bucket rate limits.
pub struct InMemoryBroker {
    shards: Vec<RwLock<HashMap<ChannelId, Arc<ChannelSlot>>>>,
    total_channels: AtomicUsize,
    cfg: InMemoryBrokerConfig,
    metrics: Arc<Metrics>,
}

struct ChannelSlot {
    stream_token_hash: [u8; 32],
    expires_at: RwLock<DateTime<Utc>>,
    ring: Mutex<RingState>,
    tx: broadcast::Sender<BrokerEvent>,
    rate: Mutex<TokenBucket>,
    metrics: Arc<Metrics>,
}

struct RingState {
    next_id: u64,
    oldest_evicted: bool,
    events: VecDeque<(u64, Bytes)>,
    total_bytes: usize,
    subscribers: usize,
    last_detached: Option<DateTime<Utc>>,
}

struct TokenBucket {
    tokens: f64,
    capacity: f64,
    refill_per_sec: f64,
    last: DateTime<Utc>,
}

impl TokenBucket {
    fn new(rate_per_min: u32, burst: u32) -> Self {
        let cap = f64::from(burst.max(1));
        Self { tokens: cap, capacity: cap, refill_per_sec: f64::from(rate_per_min.max(1)) / 60.0, last: Utc::now() }
    }

    fn allow(&mut self) -> Result<(), u64> {
        let now = Utc::now();
        let elapsed_ms = (now - self.last).num_milliseconds().max(0);
        let elapsed = (elapsed_ms as f64) / 1000.0;
        self.last = now;
        self.tokens = (self.tokens + elapsed * self.refill_per_sec).min(self.capacity);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            Ok(())
        } else {
            let needed = (1.0 - self.tokens) / self.refill_per_sec;
            Err(needed.ceil().max(1.0) as u64)
        }
    }
}

/// Decrements active subscriber count and records detach time when an SSE connection closes.
pub struct StreamGuard {
    slot: Arc<ChannelSlot>,
}

impl std::fmt::Debug for StreamGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("StreamGuard")
    }
}

impl Drop for StreamGuard {
    fn drop(&mut self) {
        if let Ok(mut ring) = self.slot.ring.lock() {
            ring.subscribers = ring.subscribers.saturating_sub(1);
            if ring.subscribers == 0 {
                ring.last_detached = Some(Utc::now());
            }
        }
        self.slot.metrics.active_streams.fetch_sub(1, Ordering::Relaxed);
    }
}

impl InMemoryBroker {
    pub fn new(cfg: InMemoryBrokerConfig, metrics: Arc<Metrics>) -> Self {
        let shards = (0..SHARDS).map(|_| RwLock::new(HashMap::new())).collect();
        Self { shards, total_channels: AtomicUsize::new(0), cfg, metrics }
    }

    fn shard(&self, id: &ChannelId) -> &RwLock<HashMap<ChannelId, Arc<ChannelSlot>>> {
        &self.shards[id.shard(SHARDS)]
    }

    fn get_authorized(&self, id: &ChannelId, token_hash: &[u8; 32]) -> Result<Arc<ChannelSlot>, BrokerError> {
        let guard = self.shard(id).read().map_err(|_| BrokerError::NotFound)?;
        let slot = guard.get(id).cloned().ok_or(BrokerError::NotFound)?;
        if !bool::from(slot.stream_token_hash.ct_eq(token_hash)) {
            return Err(BrokerError::Unauthorized);
        }
        Ok(slot)
    }
}

impl Broker for InMemoryBroker {
    fn register(&self, id: ChannelId, stream_token_hash: [u8; 32], expires_at: DateTime<Utc>) -> Result<(), BrokerError> {
        let prev = self.total_channels.fetch_add(1, Ordering::Relaxed);
        if prev >= self.cfg.max_channels {
            self.total_channels.fetch_sub(1, Ordering::Relaxed);
            return Err(BrokerError::CapacityReached);
        }
        let (tx, _rx) = broadcast::channel(self.cfg.ring_capacity.max(16));
        let slot = Arc::new(ChannelSlot {
            stream_token_hash,
            expires_at: RwLock::new(expires_at),
            ring: Mutex::new(RingState {
                next_id: 1,
                oldest_evicted: false,
                events: VecDeque::with_capacity(self.cfg.ring_capacity.min(64)),
                total_bytes: 0,
                subscribers: 0,
                last_detached: Some(Utc::now()),
            }),
            tx,
            rate: Mutex::new(TokenBucket::new(self.cfg.hook_rate_per_min, self.cfg.hook_burst)),
            metrics: Arc::clone(&self.metrics),
        });
        let inserted_new = match self.shard(&id).write() {
            Ok(mut map) => map.insert(id, slot).is_none(),
            Err(_) => {
                self.total_channels.fetch_sub(1, Ordering::Relaxed);
                return Err(BrokerError::CapacityReached);
            }
        };
        if !inserted_new {
            self.total_channels.fetch_sub(1, Ordering::Relaxed);
        } else {
            self.metrics.active_channels.fetch_add(1, Ordering::Relaxed);
            self.metrics.channels_created.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }

    fn renew(&self, id: ChannelId, stream_token_hash: &[u8; 32], new_expiry: DateTime<Utc>) -> Result<(), BrokerError> {
        let slot = self.get_authorized(&id, stream_token_hash)?;
        if let Ok(mut exp) = slot.expires_at.write() {
            *exp = new_expiry;
        }
        Ok(())
    }

    fn remove(&self, id: ChannelId, stream_token_hash: &[u8; 32]) -> Result<(), BrokerError> {
        let mut guard = self.shard(&id).write().map_err(|_| BrokerError::NotFound)?;
        let Some(slot) = guard.get(&id) else {
            return Err(BrokerError::NotFound);
        };
        if !bool::from(slot.stream_token_hash.ct_eq(stream_token_hash)) {
            return Err(BrokerError::Unauthorized);
        }
        guard.remove(&id);
        self.total_channels.fetch_sub(1, Ordering::Relaxed);
        self.metrics.active_channels.fetch_sub(1, Ordering::Relaxed);
        Ok(())
    }

    fn subscribe(&self, id: ChannelId, stream_token_hash: &[u8; 32], last_event_id: Option<u64>) -> Result<Subscription, BrokerError> {
        let slot = self.get_authorized(&id, stream_token_hash)?;
        let receiver = slot.tx.subscribe();
        let replay = {
            let mut ring = slot.ring.lock().map_err(|_| BrokerError::NotFound)?;
            ring.subscribers = ring.subscribers.saturating_add(1);
            ring.last_detached = None;
            compute_replay(&ring, last_event_id)
        };
        self.metrics.active_streams.fetch_add(1, Ordering::Relaxed);
        Ok(Subscription { replay, receiver, guard: StreamGuard { slot } })
    }

    fn publish(&self, id: ChannelId, payload: Bytes) -> PublishOutcome {
        let slot = {
            let Ok(guard) = self.shard(&id).read() else {
                return PublishOutcome::NotFound;
            };
            let Some(slot) = guard.get(&id) else {
                return PublishOutcome::NotFound;
            };
            Arc::clone(slot)
        };

        if let Ok(mut bucket) = slot.rate.lock()
            && let Err(retry_after_secs) = bucket.allow()
        {
            return PublishOutcome::RateLimited { retry_after_secs };
        }

        let event_id = {
            let Ok(mut ring) = slot.ring.lock() else {
                return PublishOutcome::NotFound;
            };
            let assigned = ring.next_id;
            ring.next_id = ring.next_id.saturating_add(1);
            let len = payload.len();
            ring.events.push_back((assigned, payload.clone()));
            ring.total_bytes = ring.total_bytes.saturating_add(len);
            while ring.events.len() > self.cfg.ring_capacity || (ring.events.len() > 1 && ring.total_bytes > self.cfg.ring_max_bytes) {
                if let Some((_, dropped)) = ring.events.pop_front() {
                    ring.total_bytes = ring.total_bytes.saturating_sub(dropped.len());
                    ring.oldest_evicted = true;
                }
            }
            assigned
        };

        let subscribers = slot.tx.send(BrokerEvent::Notification { id: event_id, payload }).unwrap_or(0);
        PublishOutcome::Delivered { id: event_id, subscribers }
    }

    fn sweep(&self, now: DateTime<Utc>, idle_evict: Duration) -> usize {
        let idle_limit = chrono::Duration::seconds(idle_evict.as_secs() as i64);
        let mut removed = 0usize;
        for shard in &self.shards {
            let Ok(mut map) = shard.write() else { continue };
            let before = map.len();
            map.retain(|_, slot| {
                let expired = slot.expires_at.read().is_ok_and(|exp| *exp <= now);
                if expired {
                    return false;
                }
                let idle = slot.ring.lock().is_ok_and(|ring| ring.subscribers == 0 && ring.last_detached.is_some_and(|t| now - t >= idle_limit));
                !idle
            });
            removed += before.saturating_sub(map.len());
        }
        if removed > 0 {
            self.total_channels.fetch_sub(removed, Ordering::Relaxed);
            self.metrics.active_channels.fetch_sub(removed as i64, Ordering::Relaxed);
            self.metrics.channels_evicted.fetch_add(removed as u64, Ordering::Relaxed);
        }
        removed
    }

    fn broadcast_reconnect(&self, reason: &str) {
        for shard in &self.shards {
            let Ok(map) = shard.read() else { continue };
            for slot in map.values() {
                let _ = slot.tx.send(BrokerEvent::Reconnect { reason: reason.to_string() });
            }
        }
    }
}

fn compute_replay(ring: &RingState, last_event_id: Option<u64>) -> ReplayPlan {
    let Some(last) = last_event_id else {
        return ReplayPlan::Events(Vec::new());
    };
    let latest_assigned = ring.next_id.saturating_sub(1);
    if last >= latest_assigned {
        return ReplayPlan::Events(Vec::new());
    }
    if let Some(&(first_kept, _)) = ring.events.front()
        && last.saturating_add(1) < first_kept
        && ring.oldest_evicted
    {
        return ReplayPlan::Resync { reason: "replay_gap" };
    }
    let missed: Vec<(u64, Bytes)> = ring.events.iter().filter(|(id, _)| *id > last).cloned().collect();
    ReplayPlan::Events(missed)
}
