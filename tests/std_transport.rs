//! End-to-end test of StdTcpTransport against a local TCP server.

#![cfg(feature = "std")]

use remote_log::{Error, Level, RemoteLogClient, ServerConfig, StdTcpTransport};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread::JoinHandle;

type Request = (String, Vec<String>, String);

/// Serves one HTTP request, captures method/headers/body, returns the
/// handler join handle and the bound port.
fn serve_once(respond_with: &'static str) -> std::io::Result<(JoinHandle<Request>, u16)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let handle = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept");
        let request = read_request(&stream);
        let mut stream = stream;
        stream.write_all(respond_with.as_bytes()).unwrap();
        stream.flush().unwrap();
        request
    });
    Ok((handle, port))
}

fn read_request(stream: &TcpStream) -> Request {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut request_line = String::new();
    reader.read_line(&mut request_line).unwrap();
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let trimmed = line.trim_end().to_string();
        if trimmed.is_empty() {
            break;
        }
        headers.push(trimmed);
    }
    let len: usize = headers
        .iter()
        .find_map(|h| h.strip_prefix("Content-Length: "))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut body = String::new();
    reader.take(len as u64).read_to_string(&mut body).unwrap();
    (request_line, headers, body)
}

fn client(port: u16) -> RemoteLogClient<StdTcpTransport> {
    RemoteLogClient::new(ServerConfig::new("127.0.0.1", port), StdTcpTransport::new())
        .with_flush_threshold(0)
}

#[test]
fn delivers_ndjson_batch() {
    let (handle, port) = serve_once("HTTP/1.1 204 No Content\r\n\r\n").unwrap();
    let mut c = client(port);
    c.log(Level::Info, "host", "hello from std").unwrap();
    c.log(Level::Warn, "host", "second line").unwrap();
    assert_eq!(c.flush().unwrap(), 2);
    assert_eq!(c.queued(), 0);
    let (request_line, headers, body) = handle.join().unwrap();
    assert!(request_line.starts_with("POST /logs HTTP/1.1"));
    assert!(headers
        .iter()
        .any(|h| h == "Content-Type: application/x-ndjson"));
    assert_eq!(body.lines().count(), 2);
    assert!(body.contains("\"level\":\"info\""));
    assert!(body.contains("\"msg\":\"hello from std\""));
    assert!(body.contains("\"msg\":\"second line\""));
}

#[test]
fn server_error_keeps_queue() {
    let (handle, port) = serve_once("HTTP/1.1 500 Internal Server Error\r\n\r\n").unwrap();
    let mut c = client(port);
    c.log(Level::Error, "host", "keep me queued").unwrap();
    let status = c.flush();
    assert_eq!(status.unwrap_err(), Error::Status(500));
    assert_eq!(c.queued(), 1);
    handle.join().unwrap();
}

#[test]
fn auth_headers_are_sent() {
    let (handle, port) = serve_once("HTTP/1.1 204 No Content\r\n\r\n").unwrap();
    let server = ServerConfig::new("127.0.0.1", port)
        .with_auth_token("t0k3n")
        .with_device_id("esp32-1");
    let mut c = RemoteLogClient::new(server, StdTcpTransport::new()).with_flush_threshold(0);
    c.log(Level::Info, "host", "x").unwrap();
    c.flush().unwrap();
    let (_req, headers, _body) = handle.join().unwrap();
    assert!(headers.iter().any(|h| h == "Authorization: Bearer t0k3n"));
    assert!(headers.iter().any(|h| h == "X-Device-Id: esp32-1"));
}
