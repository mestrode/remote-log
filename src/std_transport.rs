//! Blocking TCP transport for hosted targets (`std`), incl. ESP-IDF.

use crate::config::ServerConfig;
use crate::error::{Error, Result};
use crate::transport::{http_post, Transport};
use std::io::{Read, Write};

/// [`Transport`] over `std::net::TcpStream`, plain HTTP.
///
/// Useful on the host and on ESP32 with ESP-IDF, where `std` networking is
/// available. TLS is not supported; implement [`Transport`] with a
/// TLS-capable client for HTTPS endpoints.
#[derive(Debug, Default)]
pub struct StdTcpTransport;

impl StdTcpTransport {
    /// New transport instance.
    pub fn new() -> Self {
        Self
    }
}

/// Thin `embedded_io` wrapper around a `TcpStream`.
struct EmbeddedTcpStream(std::net::TcpStream);

#[derive(Debug)]
struct IoError;

impl embedded_io::Error for IoError {
    fn kind(&self) -> embedded_io::ErrorKind {
        embedded_io::ErrorKind::Other
    }
}

impl embedded_io::ErrorType for EmbeddedTcpStream {
    type Error = IoError;
}

impl embedded_io::Write for EmbeddedTcpStream {
    fn write(&mut self, buf: &[u8]) -> core::result::Result<usize, IoError> {
        self.0.write(buf).map_err(|_| IoError)
    }
    fn flush(&mut self) -> core::result::Result<(), IoError> {
        self.0.flush().map_err(|_| IoError)
    }
}

impl embedded_io::Read for EmbeddedTcpStream {
    fn read(&mut self, buf: &mut [u8]) -> core::result::Result<usize, IoError> {
        self.0.read(buf).map_err(|_| IoError)
    }
}

impl Transport for StdTcpTransport {
    fn send_batch(&mut self, server: &ServerConfig, body: &[u8]) -> Result<()> {
        if server.tls {
            return Err(Error::TlsUnsupported);
        }
        let stream = std::net::TcpStream::connect((server.host.as_str(), server.port))
            .map_err(|_| Error::Transport)?;
        let mut conn = EmbeddedTcpStream(stream);
        http_post(&mut conn, server, body)
    }
}
