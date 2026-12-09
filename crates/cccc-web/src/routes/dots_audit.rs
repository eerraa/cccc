//! LOCAL PATCH (Dots request audit, fork eerraa/cccc).
//!
//! An in-memory, best-effort operational diagnostic of the *top-level* MCP
//! requests that reach this Web process from a ChatGPT Dots session (the Dot
//! and its cloud sub-agents share one host session). It is not a lossless
//! audit and not a liveness signal:
//! - Calls nested inside `cccc_code_exec` / capability tools run inside the MCP
//!   router and never pass through this route, so they are not recorded.
//! - Entries are kept in memory only and reset when CCCC restarts.
//! - Nothing caller-controlled is stored except a CCCC tool name matching the
//!   tool-name pattern: no arguments, paths, commands, results, tokens or
//!   session keys.
//!
//! Entries are scoped to the exact binding (connector, group, actor,
//! generation, revision) so a rebind never mixes histories. Rejections that
//! could not be attributed to a binding are kept per connector.
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const RING_CAPACITY: usize = 200;
const TURN_COUNTERS: usize = 64;
const RECENT_IN_STATUS: usize = 20;

/// Rejection codes produced by the connector store / Dots routing.
const REJECTION_CODES: &[&str] = &[
    "conversation_not_paired",
    "dots_execution_token_required",
    "dots_token_invalid",
    "dots_task_expired",
    "dots_pairing_changed",
    "dots_actor_stopped",
    "paired_actor_stopped",
    "paired_actor_unavailable",
    "paired_actor_identity_changed",
    "paired_actor_runtime_changed",
    "actor_token_invalid",
    "connector cannot access another group",
];

#[derive(Clone)]
struct Entry {
    req_id: u64,
    ts_ms: i64,
    duration_ms: u64,
    turn_id: Option<String>,
    op: &'static str,
    auth: &'static str,
    tool: String,
    outcome: &'static str,
    code: Option<&'static str>,
}

#[derive(Default)]
struct Ring {
    entries: VecDeque<Entry>,
    /// Exact per-turn counters of recorded work requests, independent of the
    /// ring's eviction. Bounded to the most recent turns.
    turn_work: VecDeque<(String, u64, i64)>,
    evicted: u64,
}

struct Store {
    started_ms: i64,
    rings: HashMap<String, Ring>,
}

fn store() -> &'static Mutex<Store> {
    static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
    STORE.get_or_init(|| {
        Mutex::new(Store {
            started_ms: now_ms(),
            rings: HashMap::new(),
        })
    })
}

fn next_req_id() -> u64 {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    SEQ.fetch_add(1, Ordering::Relaxed)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

/// The binding scope key, from a resolved request binding or from the
/// connector-store binding of an actor. `None` unless it is a Dots binding.
pub(super) fn scope_key(connector_id: &str, binding: &Value) -> Option<String> {
    if binding["transport"] != "mcp_events" || connector_id.is_empty() {
        return None;
    }
    let part = |field: &str| binding[field].as_str().unwrap_or_default().to_owned();
    Some(format!(
        "{connector_id}|{}|{}|{}|{}",
        part("group_id"),
        part("actor_id"),
        part("generation"),
        part("revision")
    ))
}

fn unattributed_key(connector_id: &str) -> String {
    format!("{connector_id}|unattributed")
}

fn safe_tool(name: &str) -> String {
    let valid = name.starts_with("cccc_")
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if valid { name.to_owned() } else { "unknown_tool".to_owned() }
}

fn operation(tool: &str) -> &'static str {
    match tool {
        "cccc_runtime_wait_next_turn" => "claim",
        "cccc_runtime_complete_turn" => "complete",
        _ => "work",
    }
}

/// `ok` or `mcp_error` from an MCP response envelope. A successful envelope
/// whose payload reports a failed command is still `ok` at this level.
fn response_outcome(response: &Value) -> &'static str {
    if response.get("error").is_some_and(|e| !e.is_null())
        || response["result"]["isError"].as_bool().unwrap_or(false)
    {
        "mcp_error"
    } else {
        "ok"
    }
}

fn rejection_code(text: &str) -> &'static str {
    match REJECTION_CODES.iter().copied().find(|code| text.contains(code)) {
        Some("connector cannot access another group") => "group_mismatch",
        Some(code) => code,
        None => "other",
    }
}

fn push(key: String, entry: Entry) {
    let Ok(mut store) = store().lock() else {
        return;
    };
    let ring = store.rings.entry(key).or_default();
    if entry.op == "work"
        && entry.outcome != "rejected"
        && let Some(turn) = entry.turn_id.clone()
    {
        if let Some(slot) = ring.turn_work.iter_mut().find(|(t, _, _)| *t == turn) {
            slot.1 += 1;
            slot.2 = slot.2.max(entry.ts_ms);
        } else {
            ring.turn_work.push_back((turn, 1, entry.ts_ms));
            while ring.turn_work.len() > TURN_COUNTERS {
                ring.turn_work.pop_front();
            }
        }
    }
    ring.entries.push_back(entry);
    while ring.entries.len() > RING_CAPACITY {
        ring.entries.pop_front();
        ring.evicted += 1;
    }
}

/// Record one resolved (bound) Dots request after its response is known.
pub(super) fn record_bound(
    connector_id: &str,
    binding: &Value,
    tool_name: &str,
    had_token: bool,
    response: &Value,
    started: Instant,
) {
    let Some(key) = scope_key(connector_id, binding) else {
        return;
    };
    let op = operation(tool_name);
    let turn_id = match op {
        // A claim carries the new turn only in a work_available result.
        "claim" => response["result"]["structuredContent"]["turn"]["turn_id"]
            .as_str()
            .map(str::to_owned),
        _ => binding["dots_turn_id"].as_str().map(str::to_owned),
    }
    .filter(|id| !id.is_empty());
    let auth = if had_token {
        "token"
    } else if op == "claim" {
        "pairing"
    } else {
        "session"
    };
    push(
        key,
        Entry {
            req_id: next_req_id(),
            ts_ms: now_ms(),
            duration_ms: started.elapsed().as_millis() as u64,
            turn_id,
            op,
            auth,
            tool: safe_tool(tool_name),
            outcome: response_outcome(response),
            code: None,
        },
    );
}

/// Record a request the connector store refused, without a binding.
pub(super) fn record_rejected(
    connector: &Value,
    tool_name: &str,
    had_token: bool,
    error_text: &str,
    started: Instant,
) {
    // Only connectors that carry a Dots binding; ChatGPT Web / Grok are out of scope.
    if !connector["dots"].is_object() {
        return;
    }
    let Some(connector_id) = connector["connector_id"].as_str().filter(|id| !id.is_empty()) else {
        return;
    };
    push(
        unattributed_key(connector_id),
        Entry {
            req_id: next_req_id(),
            ts_ms: now_ms(),
            duration_ms: started.elapsed().as_millis() as u64,
            turn_id: None,
            op: operation(tool_name),
            auth: if had_token { "token" } else { "none" },
            tool: safe_tool(tool_name),
            outcome: "rejected",
            code: Some(rejection_code(error_text)),
        },
    );
}

fn entry_json(entry: &Entry) -> Value {
    json!({
        "req_id": entry.req_id,
        "ts_ms": entry.ts_ms,
        "duration_ms": entry.duration_ms,
        "turn_id": entry.turn_id,
        "op": entry.op,
        "auth": entry.auth,
        "tool": entry.tool,
        "outcome": entry.outcome,
        "code": entry.code,
    })
}

/// The status view for one binding: the open turn's (or, without one, the
/// last completed turn's) recorded work requests and the most recent entries.
pub(super) fn status(connector_id: &str, binding: &Value, turn_id: Option<&str>) -> Option<Value> {
    let key = scope_key(connector_id, binding)?;
    let store = store().lock().ok()?;
    let ring = store.rings.get(&key);
    let turn = turn_id.filter(|t| !t.is_empty());
    let (turn_work_count, last_work_at_ms) = turn
        .and_then(|t| {
            ring.and_then(|r| r.turn_work.iter().find(|(id, _, _)| id == t))
                .map(|(_, count, last)| (Some(*count), Some(*last)))
        })
        .unwrap_or((turn.map(|_| 0), None));
    let recent: Vec<Value> = ring
        .map(|r| r.entries.iter().rev().take(RECENT_IN_STATUS).map(entry_json).collect())
        .unwrap_or_default();
    let unattributed: Vec<Value> = store
        .rings
        .get(&unattributed_key(connector_id))
        .map(|r| r.entries.iter().rev().take(5).map(entry_json).collect())
        .unwrap_or_default();
    Some(json!({
        "scope": "top_level_requests",
        "since_ms": store.started_ms,
        "turn_id": turn,
        "turn_work_count": turn_work_count,
        "last_work_at_ms": last_work_at_ms,
        "recent": recent,
        "retained": ring.map(|r| r.entries.len()).unwrap_or_default(),
        "evicted": ring.map(|r| r.evicted).unwrap_or_default(),
        "unattributed_rejections": unattributed,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_names_outside_the_pattern_are_not_kept() {
        assert_eq!(safe_tool("cccc_repo"), "cccc_repo");
        assert_eq!(safe_tool("cccc_repo D:\\secret"), "unknown_tool");
        assert_eq!(safe_tool("other_tool"), "unknown_tool");
    }

    #[test]
    fn rejection_codes_are_fixed() {
        assert_eq!(
            rejection_code("forbidden: conversation_not_paired: use the ..."),
            "conversation_not_paired"
        );
        assert_eq!(rejection_code("free text with a path C:\\x"), "other");
        assert_eq!(
            rejection_code("connector cannot access another group"),
            "group_mismatch"
        );
    }
}
