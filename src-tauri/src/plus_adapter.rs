//! Implements the fork's `toolport-plus-api` traits over upstream items.

use std::path::PathBuf;
use toolport_plus_api::{RegistryAccess, ServerSummary};

pub struct HostAdapter;

impl RegistryAccess for HostAdapter {
    fn registry_path(&self) -> Option<PathBuf> {
        crate::registry::resolved_path()
    }

    fn servers(&self) -> Result<Vec<ServerSummary>, String> {
        let registry = crate::registry::load_resolved()?;
        Ok(registry
            .servers
            .iter()
            .map(|server| ServerSummary {
                id: server.id.clone(),
                name: server.name.clone(),
                enabled: server.enabled,
            })
            .collect())
    }

    fn profile_count(&self) -> Result<usize, String> {
        Ok(crate::registry::load_resolved()?.profiles.len())
    }
}
