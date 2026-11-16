use serde_json::{json, Value};
use toolport_plus_api::RegistryAccess;

pub mod egress {
    const REFUSED_HOSTS: &[&str] = &["toolport.app"];

    pub fn check(host: &str) -> Result<(), String> {
        if std::env::var_os("TOOLPORT_UPSTREAM_EGRESS").is_some() {
            return Ok(());
        }
        let host = host.to_ascii_lowercase();
        match REFUSED_HOSTS
            .iter()
            .find(|refused| host == **refused || host.ends_with(&format!(".{refused}")))
        {
            Some(refused) => Err(format!("egress to {refused} is disabled in this build")),
            None => Ok(()),
        }
    }
}

pub fn status(binary: &str, registry: &dyn RegistryAccess) -> Value {
    let counts = match (registry.servers(), registry.profile_count()) {
        (Ok(servers), Ok(profiles)) => json!({
            "servers": servers.len(),
            "enabledServers": servers.iter().filter(|server| server.enabled).count(),
            "profiles": profiles,
        }),
        (Err(error), _) | (_, Err(error)) => json!({ "error": error }),
    };
    json!({
        "binary": binary,
        "registryPath": registry.registry_path().map(|path| path.display().to_string()),
        "registry": counts,
    })
}
