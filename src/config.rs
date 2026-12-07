//! Configuration of the remote log server.

use alloc::string::String;

/// Where and how to reach the log server.
///
/// Intentionally structured (no URL parsing in `no_std`): host, port and
/// path are separate fields. None of these values are baked into the
/// library; the embedding application supplies them at runtime.
#[derive(Debug, Clone)]
pub struct ServerConfig {
    /// Hostname or IP of the log server (no scheme, no port).
    pub host: String,
    /// TCP port of the log server.
    pub port: u16,
    /// Whether the endpoint expects TLS. The built-in transports do not
    /// implement TLS; a custom [`crate::Transport`] can.
    pub tls: bool,
    /// Endpoint path, e.g. `/logs`. Defaults to `/logs`.
    pub path: String,
    /// Optional bearer token, sent as `Authorization: Bearer <token>`.
    pub auth_token: Option<String>,
    /// Optional device identifier, sent as `X-Device-Id`.
    pub device_id: Option<String>,
}

impl ServerConfig {
    /// New configuration for `host:port` with the default path `/logs`.
    pub fn new(host: impl Into<String>, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
            tls: false,
            path: String::from("/logs"),
            auth_token: None,
            device_id: None,
        }
    }

    /// Override the endpoint path.
    pub fn with_path(mut self, path: impl Into<String>) -> Self {
        self.path = path.into();
        self
    }

    /// Mark the endpoint as TLS (or clear the flag).
    pub fn with_tls(mut self, tls: bool) -> Self {
        self.tls = tls;
        self
    }

    /// Set the bearer token for the `Authorization` header.
    pub fn with_auth_token(mut self, token: impl Into<String>) -> Self {
        self.auth_token = Some(token.into());
        self
    }

    /// Set the `X-Device-Id` header value.
    pub fn with_device_id(mut self, device_id: impl Into<String>) -> Self {
        self.device_id = Some(device_id.into());
        self
    }
}
