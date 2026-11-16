use conduit_lib::registry;
use serde_json::{json, Value};

pub fn status(binary: &str) -> Value {
    let path = registry::resolved_path();
    let registry = registry::load_resolved();
    let counts = match &registry {
        Ok(registry) => json!({
            "servers": registry.servers.len(),
            "enabledServers": registry.servers.iter().filter(|server| server.enabled).count(),
            "profiles": registry.profiles.len(),
        }),
        Err(error) => json!({ "error": error }),
    };
    json!({
        "binary": binary,
        "registryPath": path.map(|path| path.display().to_string()),
        "registry": counts,
    })
}
