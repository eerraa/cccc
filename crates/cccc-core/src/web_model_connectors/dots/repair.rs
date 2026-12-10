//! LOCAL PATCH (re-pair keep subscription): an owner-issued, single-use
//! capability for replacing one paired session, not for changing the route.
use super::*;

pub(in super::super) const REPAIR_PREFIX: &str = "wm_repair_";

fn fixed_binding(connector: &Value) -> io::Result<Value> {
    let (dots, binding) = state(connector).ok_or_else(|| error("dots_binding_unavailable"))?;
    if binding["session_key"].as_str().is_none_or(str::is_empty)
        || binding["pairing_id"].as_str().is_none_or(str::is_empty)
    {
        return Err(error("dots_not_paired"));
    }
    if dots["execution"]["state"] == "active" {
        return Err(error("delivery_unresolved"));
    }
    Ok(binding)
}

/// The caller holds the lifecycle permit and has checked the canonical turn.
pub fn begin_dots_repairing(
    home: &HomeLayout,
    id: &str,
    group: &str,
    actor: &str,
    generation: &str,
) -> io::Result<Value> {
    dots_update(home, id, |connector| {
        let binding = fixed_binding(connector)?;
        if binding["group_id"] != group || binding["actor_id"] != actor
            || binding["generation"] != generation
        {
            return Err(error("pairing_changed"));
        }
        let (mut pair, result) = pairing_candidate(group, actor, generation, false, REPAIR_PREFIX);
        pair["repair"] = json!(true);
        pair["transport"] = json!("mcp_events");
        pair["revision"] = binding["revision"].clone();
        pair["replaces_pairing_id"] = binding["pairing_id"].clone();
        connector["pairings"][route_key(group, actor)] = pair;
        Ok(result)
    })
}

/// Discover only the target of an unspent code. This snapshot is not authority:
/// the commit below checks the code and binding again under the store lock.
pub(in super::super) fn repair_target(connector: &Value, code: &str) -> io::Result<Value> {
    let (_, binding) = state(connector).ok_or_else(|| error("pairing_invalid"))?;
    let group = binding["group_id"].as_str().ok_or_else(|| error("pairing_invalid"))?;
    let actor = binding["actor_id"].as_str().ok_or_else(|| error("pairing_invalid"))?;
    let pair = pairing_for_actor(connector, group, actor).ok_or_else(|| error("pairing_invalid"))?;
    if !code.starts_with(REPAIR_PREFIX) || pair["repair"] != true
        || pair["transport"] != "mcp_events" || pair["state"] != "waiting"
        || pair["code_hash"] != hash(code)
    {
        return Err(error("pairing_invalid"));
    }
    if pair["expires_at_ms"].as_i64().is_none_or(|t| t <= now_ms()) {
        return Err(error("pairing_expired"));
    }
    if ["group_id", "actor_id", "generation", "revision"].iter()
        .any(|field| pair[*field] != binding[*field])
        || pair["replaces_pairing_id"] != binding["pairing_id"]
    {
        return Err(error("pairing_changed"));
    }
    Ok(json!({"repair":true,"transport":"mcp_events","group_id":group,"actor_id":actor,
        "generation":binding["generation"],"pairing_id":pair["pairing_id"]}))
}

pub fn confirm_dots_repairing(
    home: &HomeLayout,
    id: &str,
    expected: &Value,
    code: &str,
    session: &str,
) -> io::Result<()> {
    dots_update(home, id, |connector| {
        let target = repair_target(connector, code)?;
        if target != *expected || session.is_empty() {
            return Err(error("pairing_changed"));
        }
        let binding = fixed_binding(connector)?;
        if binding["session_key"] == session {
            return Err(error("dots_session_unchanged"));
        }
        let key = route_key(target["group_id"].as_str().expect("checked group"),
                            target["actor_id"].as_str().expect("checked actor"));
        if connector["bindings"].as_object().is_none_or(|bindings|
            bindings.iter().any(|(other, b)| other != &key && b["session_key"] == session))
        {
            return Err(error("binding_conflict"));
        }
        connector["bindings"][&key]["session_key"] = json!(session);
        connector["bindings"][&key]["pairing_id"] = target["pairing_id"].clone();
        connector["bindings"][&key]["updated_at"] = json!(cccc_contracts::utc_now());
        connector["dots"].as_object_mut().expect("checked Dots").remove("claim_rejection");
        connector["pairings"].as_object_mut().expect("checked candidate").remove(&key);
        Ok(())
    })
}
