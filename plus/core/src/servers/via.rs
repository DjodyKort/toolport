//! Where a server is viaed: through the gateway, or only as a direct client entry. A `direct`
//! server is kept switched off, so no gateway connects to it, and `client direct add` gives it to
//! a client that signs in by itself. That is the way for a remote server whose authorization
//! server admits only the clients it approved (Figma answers 403 to Toolport's registration).

use serde_json::{json, Value};
use toolport_plus_api::{Host, ServerRecord};

use super::ServerError;

pub const GATEWAY: &str = "gateway";
pub const DIRECT: &str = "direct";
pub const VIAS: [&str; 2] = [GATEWAY, DIRECT];

/// The canonical via for a name given by a caller, or why it is refused.
pub fn parse(raw: &str) -> Result<&'static str, String> {
    let raw = raw.trim();
    VIAS.iter()
        .find(|via| **via == raw)
        .copied()
        .ok_or_else(|| format!("via must be {GATEWAY} or {DIRECT}"))
}

/// The via behind a stored value; anything unreadable counts as the gateway.
pub fn normalize(stored: Option<&str>) -> &'static str {
    match stored {
        Some(DIRECT) => DIRECT,
        _ => GATEWAY,
    }
}

pub fn of(server: &ServerRecord) -> &'static str {
    normalize(server.fork.via.as_deref())
}

/// A direct server that was switched on again, in the app or by hand: the gateway connects to it
/// after all, and fails there when it cannot sign in.
pub fn switched_on_again(server: &ServerRecord) -> bool {
    of(server) == DIRECT && server.enabled
}

/// Stores the via and the global switch that goes with it in one registry write: `direct`
/// switches the server off, `gateway` switches it on.
pub fn apply(
    host: &dyn Host,
    server: &ServerRecord,
    via: &'static str,
) -> Result<Value, ServerError> {
    let direct = via == DIRECT;
    host.transact(&mut |tx| {
        tx.set_via(&server.id, direct.then_some(DIRECT))?;
        tx.set_server_enabled(&server.id, !direct)
    })
    .map_err(ServerError::Rejected)?;
    Ok(json!({
        "id": server.id,
        "name": server.name,
        "via": via,
        "enabled": !direct,
        "changed": via != of(server) || server.enabled == direct,
    }))
}

#[cfg(test)]
mod tests;
