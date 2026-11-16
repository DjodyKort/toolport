use std::path::PathBuf;

/// Plain mirror of the few `ServerEntry` fields the fork reads. Every extra
/// field the fork logic needs has to be added here and copied by the adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerSummary {
    pub id: String,
    pub name: String,
    pub enabled: bool,
}

pub trait RegistryAccess {
    fn registry_path(&self) -> Option<PathBuf>;
    fn servers(&self) -> Result<Vec<ServerSummary>, String>;
    fn profile_count(&self) -> Result<usize, String>;
}
