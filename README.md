# remote-log

Remote logging client library for embedded devices, written in Rust.

`remote-log` buffers log entries in a bounded in-memory queue and ships them
as newline-delimited JSON (NDJSON) batches to an HTTP server of your choice.
The library is transport-agnostic and `no_std`-first, which makes it a good
fit for microcontrollers; ESP32 is the primary target of the first release.

Nothing about your server is baked into this library: host, port, endpoint
path and credentials are supplied at runtime by the application.

## Features

- `no_std` core with `alloc`, one small dependency (`embedded-io`)
- Bounded queue: a full queue is reported (`Error::QueueFull`), entries are
  never silently truncated
- Batched delivery with monotonic sequence numbers
- Transport-agnostic: bring any `embedded_io` connection, or use the blocking
  `std` TCP transport on hosted targets
- Optional `log` facade integration (feature `log`)
- Plain HTTP/1.1 by design; TLS is a transport concern (see below)

## Wire protocol

Each flush sends one HTTP request per batch:

```text
POST /logs HTTP/1.1
Host: <server-host>
Authorization: Bearer <token>        (optional)
X-Device-Id: <device-id>            (optional)
Content-Type: application/x-ndjson
Content-Length: <n>
Connection: close

{"seq":1,"ts":1700000000000,"level":"info","target":"app","msg":"boot"}
{"seq":2,"ts":null,"level":"warn","target":"sensor","msg":"i2c timeout"}
```

- `seq`: monotonic per-client sequence number (starts at 1)
- `ts`: device timestamp in ms since the Unix epoch, `null` without a time
  source (entries are then ordered by `seq`)
- `level`: `trace` | `debug` | `info` | `warn` | `error`
- `target`: origin (e.g. module path), `msg`: the message

Any `2xx` response marks the batch as delivered; anything else (or a
transport error) keeps the entries queued for the next flush. The server side
is not part of this repository: any endpoint that accepts the request above
works (nginx + PHP, a small Go service, ...).

## Usage

The crate is not published to crates.io yet; depend on the git URL:

```toml
[dependencies]
remote-log = { git = "https://github.com/mestrode/remote-log.git", features = ["std"] }
```

### Hosted / ESP-IDF (`std`)

```rust
use remote_log::{Level, RemoteLogClient, ServerConfig, StdTcpTransport};

let server = ServerConfig::new("192.0.2.10", 8080)  // your server
    .with_auth_token("token-loaded-at-runtime");    // your token
let mut client = RemoteLogClient::new(server, StdTcpTransport::new());

client.log(Level::Info, "app", "boot complete")?;
client.log(Level::Warn, "sensor", "i2c timeout")?;
client.flush()?; // one NDJSON batch, entries removed on 2xx
```

### ESP32 with ESP-IDF

ESP-IDF gives you `std` and `std::net`. Connect Wi-Fi with `esp-idf-svc`,
then use `StdTcpTransport` exactly as above. For HTTPS either terminate TLS
in front of your device-facing endpoint or implement `Transport` with
`EspHttpClient` (see `src/transport.rs`).

### ESP32 with esp-hal (`no_std`) and other bare-metal targets

Bring your own connection type: `remote-log` speaks HTTP/1.1 over any
`embedded_io::Read + Write` stream (embassy-net TCP sockets, smoltcp, a TLS
session, ...):

```rust
use remote_log::{RemoteLogClient, ServerConfig, SimpleHttpTransport};

// your_network_stack opens a connected TCP stream:
fn connect(server: &ServerConfig) -> remote_log::Result<TcpStream> { todo!() }

let transport = SimpleHttpTransport::new(connect);
let mut client = RemoteLogClient::new(ServerConfig::new("192.0.2.10", 80), transport);
client.log(Level::Error, "motor", "overcurrent")?;
client.flush()?;
```

### `log` facade

```rust
use remote_log::{RemoteLogClient, RemoteLogger, ServerConfig, StdTcpTransport};
use log::LevelFilter;

let client = RemoteLogClient::new(ServerConfig::new("192.0.2.10", 8080), StdTcpTransport::new());
RemoteLogger::new(client, LevelFilter::Info).init()?;

log::info!("temperature {t} outside range", t = 41);
log::logger().flush(); // or call flush() from a timer / idle loop
```

Enable with `features = ["log"]`.

## Behavior notes

- The queue is bounded (default 256 entries, `with_queue_capacity`). A full
  queue returns `Error::QueueFull` from `log()`.
- `flush()` sends the queue in batches (default max 4096 bytes per request,
  `with_max_body_bytes`).
- Failed batches (connection error, non-2xx status) stay queued; call
  `flush()` again later. Back off in the caller when the server is
  unreachable.
- Timestamps: configure `with_timestamp(fn() -> u64)`; without it `ts` is
  `null`.
- Auto-flush: once `flush_threshold` entries are queued (default 32) the next
  `log()` call flushes; `with_flush_threshold(0)` disables auto-flush.
- TLS/HTTPS is intentionally not built in: implement the `Transport` trait
  with a TLS client from your platform (esp-idf-svc `EspHttpClient`,
  embedded-tls, rustls on std targets, ...).

## Security notes

- The library never hardcodes endpoints or credentials. Load server address
  and tokens from device configuration or provisioning, not from source.
- Log messages can contain anything your application logs, including
  potentially sensitive runtime data; treat the transport channel
  accordingly (use TLS if the data matters).

## Development

```sh
cargo test --all-features                                  # unit + integration tests
cargo clippy --all-features --all-targets -- -D warnings
cargo build --no-default-features --target thumbv7em-none-eabihf  # no_std proof
```

CI runs the same gates (see `.github/workflows/ci.yml`).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined by the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.
