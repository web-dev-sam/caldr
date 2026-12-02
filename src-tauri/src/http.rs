//! The HTTPS client for the public services caldr asks (place search, weather): rustls with the bundled
//! Mozilla roots, the same on every platform, and `caldr/<version>` as the user agent their fair-use
//! terms ask for.

use std::sync::Arc;
use std::time::Duration;

/// A client that gives up on a request after `timeout`.
pub(crate) fn client(timeout: Duration) -> Result<reqwest::Client, Box<dyn std::error::Error>> {
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let tls = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()?
    .with_root_certificates(roots)
    .with_no_client_auth();
    Ok(reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .timeout(timeout)
        .user_agent(concat!("caldr/", env!("CARGO_PKG_VERSION")))
        .build()?)
}
