const REFUSED_HOSTS: &[&str] = &["toolport.app"];

pub(super) fn check(host: &str) -> Result<(), String> {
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

#[cfg(test)]
mod tests {
    use super::check;

    #[test]
    fn refuses_listed_host_and_subdomains() {
        assert!(check("toolport.app").is_err());
        assert!(check("Updates.Toolport.App").is_err());
    }

    #[test]
    fn allows_other_hosts() {
        assert!(check("github.com").is_ok());
        assert!(check("nottoolport.app").is_ok());
    }
}
