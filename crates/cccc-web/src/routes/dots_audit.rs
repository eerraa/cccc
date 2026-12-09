//! LOCAL PATCH (Dots request audit, fork eerraa/cccc).
//!
//! An in-memory, best-effort operational diagnostic of the *top-level* MCP
//! requests that reach this Web process from a ChatGPT Dots session (the Dot
//! and its cloud sub-agents share one host session). It is not a lossless
//! audit and not a liveness signal:
//! - Calls nested inside `cccc_code_exec` / capability tools run inside the MCP
//!   router and never pass through this route, so they are not recorded.
//! - Entries are kept in memory only and reset when the CCCC Web process
//!   restarts. A request is recorded when its response is known, so a call
//!   still running is not shown yet; pair/status calls are handled earlier and
//!   are not recorded.
//! - Nothing caller-controlled is stored: the tool name is kept only when it is
//!   in CCCC's own web-model tool catalog (otherwise `unknown_tool`), and
//!   rejection reasons are mapped to a fixed code set (otherwise `other`). No
//!   arguments, paths, commands, results, tokens or session keys.
//!
//! Entries are scoped to the exact binding (connector, group, actor,
//! generation, revision) so a rebind never mixes histories. Rejections that
//! could not be attributed to a binding are kept per connector.
use cccc_core::web_model_connectors as connectors;
use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const RING_CAPACITY: usize = 200;
const TURN_COUNTERS: usize = 64;
const RECENT_IN_STATUS: usize = 20;
const UNATTRIBUTED_IN_STATUS: usize = 5;
/// Global cap on scopes (bindings plus per-connector unattributed rings).
/// Old revisions and removed connectors are evicted least-recently-used.
const MAX_SCOPES: usize = 32;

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
    // LOCAL PATCH (late request attribution): evidence for a refused request only.
    relation: Option<&'static str>,
    op: &'static str,
    auth: &'static str,
    tool: &'static str,
    outcome: &'static str,
    code: Option<&'static str>,
}

#[derive(Default)]
struct Ring {
    entries: VecDeque<Entry>,
    /// Exact per-turn counters of recorded work requests, independent of the
    /// ring's eviction. Bounded to the most recent turns.
    turn_work: VecDeque<(String, u64, i64)>,
    /// Whether any turn counter was ever evicted: a missing counter is then
    /// "not known", not zero.
    turn_counters_evicted: bool,
    /// LOCAL PATCH (session standing access): answered work requests made
    /// outside any turn (paired-session authority), with the last time.
    session_work: (u64, Option<i64>),
    evicted: u64,
    last_ms: i64,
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

/// Only names from CCCC's own web-model tool catalog are kept.
fn safe_tool(name: &str) -> &'static str {
    cccc_core::web_model_tool_names()
        .chain(["cccc_pair", "cccc_connector_status"])
        .find(|known| *known == name)
        .unwrap_or("unknown_tool")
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
    if !store.rings.contains_key(&key) && store.rings.len() >= MAX_SCOPES {
        // Least recently written scope goes first; the incoming one is newest.
        if let Some(oldest) = store
            .rings
            .iter()
            .min_by_key(|(_, ring)| ring.last_ms)
            .map(|(k, _)| k.clone())
        {
            store.rings.remove(&oldest);
        }
    }
    let ring = store.rings.entry(key).or_default();
    ring.last_ms = entry.ts_ms;
    if entry.op == "work" && entry.outcome != "rejected" && entry.turn_id.is_none() {
        ring.session_work.0 += 1;
        ring.session_work.1 = Some(ring.session_work.1.map_or(entry.ts_ms, |t| t.max(entry.ts_ms)));
    }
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
                ring.turn_counters_evicted = true;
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
            relation: None,
            op,
            auth,
            tool: safe_tool(tool_name),
            outcome: response_outcome(response),
            code: None,
        },
    );
}

// LOCAL PATCH (late request attribution): never return a route or mutate
// connector state. A supplied but unusable credential cannot fall back to
// session evidence, even if its JSON value is null or not a string.
struct Attribution {
    key: String,
    turn_id: Option<String>,
    relation: &'static str,
    auth: &'static str,
}

fn rejected_attribution(
    connector: &Value,
    connector_id: &str,
    request: &Value,
    now: DateTime<Utc>,
) -> Option<Attribution> {
    let dots = &connector["dots"];
    let active = &dots["execution"];
    let last = &dots["last_execution"];
    let supplied = request["params"]["arguments"].get("actor_token");
    let (binding, turn_id, relation, auth) = if let Some(token) = supplied {
        let turn = connectors::dots_token_turn(connector, token.as_str()?)?;
        let binding = connectors::binding_for_actor(
            connector,
            dots["group_id"].as_str()?,
            dots["actor_id"].as_str()?,
            dots["generation"].as_str()?,
        )?;
        let in_turn = active["state"] == "active"
            && active["epoch"] == dots["epoch"]
            && active["turn_id"].as_str() == Some(turn.as_str());
        let relation = if in_turn { "in_turn" } else { "late_verified" };
        (binding, Some(turn), relation, "token")
    } else {
        let session = connectors::session_key(connector, &request["params"]["_meta"]).ok()?;
        let binding = connectors::binding_for_session(connector, &session)?;
        let (turn, relation) = if active["state"] == "active" {
            match active["turn_id"].as_str()
                .filter(|t| !t.is_empty() && active["epoch"] == dots["epoch"])
            {
                Some(t) => (Some(t), "in_turn"),
                None => (None, "no_turn"),
            }
        } else if last["state"] == "completed"
            && last["epoch"] == dots["epoch"]
            && let Some(t) = last["turn_id"].as_str().filter(|id| !id.is_empty())
            && last["completed_at"].as_str().is_some_and(|s| recently_completed(s, now))
        {
            (Some(t), "late_probable")
        } else {
            (None, "no_turn")
        };
        (binding, turn.map(str::to_owned), relation, "session")
    };
    // binding_for_session is connector-wide. Never borrow turn evidence
    // from a different actor, generation, revision, or non-Dots binding.
    if dots["epoch"].as_str().is_none_or(str::is_empty)
        || !["group_id", "actor_id", "generation", "revision"].iter().all(|f| {
            dots[*f].as_str().is_some_and(|s| !s.is_empty()) && binding[*f] == dots[*f]
        })
    {
        return None;
    }
    Some(Attribution {
        key: scope_key(connector_id, &binding)?,
        turn_id,
        relation,
        auth,
    })
}

fn recently_completed(completed_at: &str, now: DateTime<Utc>) -> bool {
    DateTime::parse_from_rfc3339(completed_at).is_ok_and(|end| {
        (TimeDelta::zero()..=TimeDelta::minutes(30)).contains(&now.signed_duration_since(end))
    })
}

/// Record a refused request with the strongest available display evidence.
pub(super) fn record_rejected(
    connector: &Value,
    request: &Value,
    tool_name: &str,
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
    let now = Utc::now();
    let attribution = rejected_attribution(connector, connector_id, request, now);
    let (key, turn_id, relation, auth) = match attribution {
        Some(a) => (a.key, a.turn_id, Some(a.relation), a.auth),
        None => {
            let supplied = request["params"]["arguments"].get("actor_token").is_some();
            let auth = if supplied { "token_unverified" } else { "none" };
            (unattributed_key(connector_id), None, None, auth)
        }
    };
    push(
        key,
        Entry {
            req_id: next_req_id(),
            ts_ms: now.timestamp_millis(),
            duration_ms: started.elapsed().as_millis() as u64,
            turn_id,
            relation,
            op: operation(tool_name),
            auth,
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
        "relation": entry.relation,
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
    let turn = turn_id.filter(|t| !t.is_empty());
    // Copy a small snapshot under the lock; serialize outside it.
    let (since_ms, counter, counters_evicted, recent, retained, evicted, unattributed, late, session) = {
        let store = store().lock().ok()?;
        let ring = store.rings.get(&key);
        let counter = turn.and_then(|t| {
            ring.and_then(|r| r.turn_work.iter().find(|(id, _, _)| id == t))
                .map(|(_, count, last)| (*count, *last))
        });
        // LOCAL PATCH (late request attribution): count the whole retained
        // binding ring for this turn, not just the shorter recent display list.
        let mut late = (0usize, 0usize, None::<i64>); // verified, probable, last
        if let (Some(r), Some(t)) = (ring, turn) {
            for e in r.entries.iter().filter(|e| e.turn_id.as_deref() == Some(t)) {
                match e.relation {
                    Some("late_verified") => late.0 += 1,
                    Some("late_probable") => late.1 += 1,
                    _ => continue,
                }
                late.2 = Some(late.2.map_or(e.ts_ms, |ms| ms.max(e.ts_ms)));
            }
        }
        let recent: Vec<Entry> = ring
            .map(|r| r.entries.iter().rev().take(RECENT_IN_STATUS).cloned().collect())
            .unwrap_or_default();
        let unattributed: Vec<Entry> = store
            .rings
            .get(&unattributed_key(connector_id))
            .map(|r| r.entries.iter().rev().take(UNATTRIBUTED_IN_STATUS).cloned().collect())
            .unwrap_or_default();
        (
            store.started_ms,
            counter,
            ring.is_some_and(|r| r.turn_counters_evicted),
            recent,
            ring.map(|r| r.entries.len()).unwrap_or_default(),
            ring.map(|r| r.evicted).unwrap_or_default(),
            unattributed,
            late,
            ring.map(|r| r.session_work).unwrap_or_default(),
        )
    };
    // A missing counter is 0 only when no counter was ever evicted.
    let (turn_work_count, last_work_at_ms) = match (turn, counter) {
        (_, Some((count, last))) => (Some(count), Some(last)),
        (Some(_), None) if !counters_evicted => (Some(0), None),
        _ => (None, None),
    };
    Some(json!({
        "scope": "top_level_requests",
        "since_ms": since_ms,
        "turn_id": turn,
        "turn_work_count": turn_work_count,
        "last_work_at_ms": last_work_at_ms,
        "session_work": { "count": session.0, "last_at_ms": session.1 },
        "late": { "count": late.0 + late.1, "verified": late.0, "probable": late.1,
            "last_at_ms": late.2, "retained_only": true },
        "recent": recent.iter().map(entry_json).collect::<Vec<_>>(),
        "recent_limit": RECENT_IN_STATUS,
        "retained": retained,
        "retained_limit": RING_CAPACITY,
        "evicted": evicted,
        "unattributed_rejections": unattributed.iter().map(entry_json).collect::<Vec<_>>(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_session_window_is_inclusive_and_never_future() {
        let now = "2026-12-09T12:00:00Z".parse::<DateTime<Utc>>().unwrap();
        assert!(recently_completed("2026-12-09T12:00:00Z", now));
        assert!(recently_completed("2026-12-09T20:30:00+09:00", now));
        assert!(!recently_completed("2026-12-09T11:29:59.999Z", now));
        assert!(!recently_completed("2026-12-09T12:00:00.000001Z", now));
        assert!(!recently_completed("not a timestamp", now));
    }

    #[test]
    fn only_catalog_tool_names_are_kept() {
        assert_eq!(safe_tool("cccc_runtime_wait_next_turn"), "cccc_runtime_wait_next_turn");
        assert_eq!(safe_tool("cccc_made_up_user_value"), "unknown_tool");
        assert_eq!(safe_tool("cccc_repo D:\\secret"), "unknown_tool");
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
