//! Transport abstraction: how batches reach the server.

use crate::config::ServerConfig;
use crate::error::{Error, Result};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::marker::PhantomData;

/// Sends one NDJSON batch to the configured server.
///
/// Implement this trait to plug in any HTTP client, e.g. the ESP-IDF
/// `EspHttpClient` or a TLS-capable client of your network stack.
pub trait Transport {
    /// POST one batch body to `server`. On `Ok(())` the batch counts as
    /// delivered and is removed from the queue; on `Err` it stays queued.
    fn send_batch(&mut self, server: &ServerConfig, body: &[u8]) -> Result<()>;
}

/// Minimal blocking HTTP/1.1 POST over any [`embedded_io`] connection.
///
/// The building block for `no_std` targets: supply a connected stream (TCP
/// socket, TLS session, ...) and the request/response handling is done for
/// you. Only the status line is read; the response body is ignored.
///
/// ```text
/// POST <path> HTTP/1.1
/// Host: <host>[:port]
/// Authorization: Bearer <token>     (optional)
/// X-Device-Id: <device-id>         (optional)
/// Content-Type: application/x-ndjson
/// Content-Length: <n>
/// Connection: close
/// ```
pub fn http_post<C>(conn: &mut C, server: &ServerConfig, body: &[u8]) -> Result<()>
where
    C: embedded_io::Read + embedded_io::Write,
{
    let mut req = String::with_capacity(256 + body.len());

    req.push_str("POST ");
    if !server.path.starts_with('/') {
        req.push('/');
    }
    req.push_str(&server.path);
    req.push_str(" HTTP/1.1\r\nHost: ");
    req.push_str(&server.host);
    let default_port = if server.tls { 443 } else { 80 };
    if server.port != default_port {
        req.push(':');
        req.push_str(&format!("{}", server.port));
    }
    req.push_str("\r\n");
    if let Some(token) = &server.auth_token {
        req.push_str("Authorization: Bearer ");
        req.push_str(token);
        req.push_str("\r\n");
    }
    if let Some(device_id) = &server.device_id {
        req.push_str("X-Device-Id: ");
        req.push_str(device_id);
        req.push_str("\r\n");
    }
    req.push_str("Content-Type: application/x-ndjson\r\nContent-Length: ");
    req.push_str(&format!("{}", body.len()));
    req.push_str("\r\nConnection: close\r\n\r\n");

    write_all(conn, req.as_bytes())?;
    write_all(conn, body)?;
    conn.flush().map_err(|_| Error::Transport)?;

    let status_line = read_status_line(conn)?;
    parse_status(&status_line)
}

/// Transport adapter that opens a fresh connection per batch through a
/// user-supplied connect function and speaks minimal HTTP/1.1 over it.
///
/// The connect function receives the active ServerConfig and returns a
/// connected embedded_io stream (TCP, TLS, ...).
pub struct SimpleHttpTransport<C, F> {
    connect: F,
    _connection: PhantomData<C>,
}

impl<C, F> SimpleHttpTransport<C, F>
where
    F: FnMut(&ServerConfig) -> Result<C>,
{
    /// Wrap a connect function.
    pub fn new(connect: F) -> Self {
        Self {
            connect,
            _connection: PhantomData,
        }
    }
}

impl<C, F> Transport for SimpleHttpTransport<C, F>
where
    C: embedded_io::Read + embedded_io::Write,
    F: FnMut(&ServerConfig) -> Result<C>,
{
    fn send_batch(&mut self, server: &ServerConfig, body: &[u8]) -> Result<()> {
        let mut conn = (self.connect)(server)?;
        http_post(&mut conn, server, body)
    }
}

fn write_all<C: embedded_io::Write>(conn: &mut C, mut buf: &[u8]) -> Result<()> {
    while !buf.is_empty() {
        match conn.write(buf) {
            Ok(0) => return Err(Error::Transport),
            Ok(n) => buf = &buf[n..],
            Err(_) => return Err(Error::Transport),
        }
    }
    Ok(())
}

fn read_status_line<C: embedded_io::Read>(conn: &mut C) -> Result<Vec<u8>> {
    let mut line: Vec<u8> = Vec::new();
    loop {
        let mut byte = [0u8; 1];
        match conn.read(&mut byte) {
            Ok(0) => break,
            Ok(_) => {
                line.push(byte[0]);
                if byte[0] == b'\n' || line.len() >= 128 {
                    break;
                }
            }
            Err(_) => return Err(Error::Transport),
        }
    }
    if line.is_empty() {
        return Err(Error::Transport);
    }
    Ok(line)
}

fn parse_status(line: &[u8]) -> Result<()> {
    let text = core::str::from_utf8(line).map_err(|_| Error::Transport)?;
    let code = text
        .split_ascii_whitespace()
        .nth(1)
        .and_then(|word| word.get(0..3))
        .and_then(|digits| digits.parse::<u16>().ok());
    match code {
        Some(c) if (200..300).contains(&c) => Ok(()),
        Some(c) => Err(Error::Status(c)),
        None => Err(Error::Transport),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    #[derive(Debug)]
    struct MockError;

    impl embedded_io::Error for MockError {
        fn kind(&self) -> embedded_io::ErrorKind {
            embedded_io::ErrorKind::Other
        }
    }

    struct MockConn {
        sent: Vec<u8>,
        response: &'static [u8],
    }

    impl embedded_io::ErrorType for MockConn {
        type Error = MockError;
    }

    impl embedded_io::Write for MockConn {
        fn write(&mut self, buf: &[u8]) -> core::result::Result<usize, MockError> {
            self.sent.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> core::result::Result<(), MockError> {
            Ok(())
        }
    }

    impl embedded_io::Read for MockConn {
        fn read(&mut self, buf: &mut [u8]) -> core::result::Result<usize, MockError> {
            if self.response.is_empty() {
                return Ok(0);
            }
            let n = buf.len().min(self.response.len());
            buf[..n].copy_from_slice(&self.response[..n]);
            self.response = &self.response[n..];
            Ok(n)
        }
    }

    fn server() -> ServerConfig {
        ServerConfig::new("192.0.2.10", 8080)
    }

    #[test]
    fn http_post_builds_request() {
        let mut conn = MockConn {
            sent: Vec::new(),
            response: b"HTTP/1.1 204 No Content\r\n\r\n",
        };
        http_post(&mut conn, &server(), b"{\"x\":1}\n").unwrap();
        let text = core::str::from_utf8(&conn.sent).unwrap();
        assert!(text.starts_with("POST /logs HTTP/1.1\r\n"));
        assert!(text.contains("Host: 192.0.2.10:8080\r\n"));
        assert!(text.contains("Content-Type: application/x-ndjson\r\n"));
        assert!(text.contains("Content-Length: 8\r\n"));
        assert!(text.ends_with("Connection: close\r\n\r\n{\"x\":1}\n"));
    }

    #[test]
    fn http_post_maps_status_codes() {
        let mut conn = MockConn {
            sent: Vec::new(),
            response: b"HTTP/1.1 500 Internal Server Error\r\n\r\n",
        };
        assert_eq!(
            http_post(&mut conn, &server(), b"x"),
            Err(Error::Status(500))
        );

        let mut conn = MockConn {
            sent: Vec::new(),
            response: b"garbage",
        };
        assert_eq!(http_post(&mut conn, &server(), b"x"), Err(Error::Transport));
    }

    #[test]
    fn http_post_sends_auth_headers() {
        let s = server().with_auth_token("t0k3n").with_device_id("esp-1");
        let mut conn = MockConn {
            sent: Vec::new(),
            response: b"HTTP/1.1 200 OK\r\n\r\n",
        };
        http_post(&mut conn, &s, b"").unwrap();
        let text = core::str::from_utf8(&conn.sent).unwrap();
        assert!(text.contains("Authorization: Bearer t0k3n\r\n"));
        assert!(text.contains("X-Device-Id: esp-1\r\n"));
    }

    #[test]
    fn default_port_omitted_from_host() {
        let s = ServerConfig::new("192.0.2.10", 80);
        let mut conn = MockConn {
            sent: Vec::new(),
            response: b"HTTP/1.1 204 No Content\r\n\r\n",
        };
        http_post(&mut conn, &s, b"").unwrap();
        let text = core::str::from_utf8(&conn.sent).unwrap();
        assert!(text.contains("Host: 192.0.2.10\r\n"));
    }
}
