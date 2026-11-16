//! Fork hook points: every function does nothing unless the `plus` feature is on.

#[cfg(feature = "plus")]
mod egress;

/// Refuse a request before the connection phase when the fork blocks its host.
pub(crate) fn egress_check(uri: &ureq::http::Uri) -> Result<(), ureq::Error> {
    #[cfg(feature = "plus")]
    if let Some(host) = uri.host() {
        egress::check(host).map_err(|message| ureq::Error::Other(message.into()))?;
    }
    #[cfg(feature = "plus-a")]
    if let Some(host) = uri.host() {
        toolport_plus_logic::egress::check(host)
            .map_err(|message| ureq::Error::Other(message.into()))?;
    }
    #[cfg(not(any(feature = "plus", feature = "plus-a")))]
    let _ = uri;
    Ok(())
}
