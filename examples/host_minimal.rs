//! Minimal host example: queue two entries and flush them over TCP.
//! Run with: cargo run --example host_minimal --features std

#[cfg(feature = "std")]
fn main() -> std::io::Result<()> {
    use remote_log::Level;
    use remote_log::RemoteLogClient;
    use remote_log::ServerConfig;
    use remote_log::StdTcpTransport;

    let server = ServerConfig::new("127.0.0.1", 8080);
    let mut client = RemoteLogClient::new(server, StdTcpTransport::new()).with_flush_threshold(0);

    client.log(Level::Info, "demo", "service started").ok();
    client.log(Level::Warn, "demo", "disk usage at 90%").ok();

    match client.flush() {
        Ok(n) => println!("delivered {} entr{}", n, if n == 1 { "y" } else { "ies" }),
        Err(e) => eprintln!("delivery failed ({}), entries stay queued", e),
    }
    Ok(())
}

#[cfg(not(feature = "std"))]
fn main() {
    eprintln!("this example needs the \"std\" feature");
}
