//! Integration with the `log` facade (feature `log`).

use crate::client::RemoteLogClient;
use crate::entry::Level;
use crate::transport::Transport;
use alloc::boxed::Box;
use alloc::format;
use log::{LevelFilter, Log, Metadata, Record};

/// `log` facade adapter over a [`RemoteLogClient`].
///
/// Log records are enqueued (and auto-flushed) by the client. Transport
/// errors are swallowed (standard behavior of log facades); failed batches
/// stay queued for the next flush.
pub struct RemoteLogger<T: Transport> {
    client: spin::Mutex<RemoteLogClient<T>>,
    max_level: LevelFilter,
}

impl<T: Transport + Send + 'static> RemoteLogger<T> {
    /// Wrap a client, filtering records above `max_level`.
    pub fn new(client: RemoteLogClient<T>, max_level: LevelFilter) -> Self {
        Self {
            client: spin::Mutex::new(client),
            max_level,
        }
    }

    /// Install this logger as the global `log` logger.
    ///
    /// Leaks one boxed instance; call once at startup. The `log` facade has
    /// no uninstall, so the leak matches the facade's own lifetime model.
    pub fn init(self) -> Result<(), log::SetLoggerError> {
        let leaked: &'static Self = Box::leak(Box::new(self));
        log::set_logger(leaked)?;
        log::set_max_level(leaked.max_level);
        Ok(())
    }
}

impl From<log::Level> for Level {
    fn from(level: log::Level) -> Self {
        match level {
            log::Level::Error => Level::Error,
            log::Level::Warn => Level::Warn,
            log::Level::Info => Level::Info,
            log::Level::Debug => Level::Debug,
            log::Level::Trace => Level::Trace,
        }
    }
}

impl<T: Transport + Send> Log for RemoteLogger<T> {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= self.max_level
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let message = format!("{}", record.args());
        let target = record.target();
        let mut client = self.client.lock();
        let _ = client.log(Level::from(record.level()), target, &message);
    }

    fn flush(&self) {
        let mut client = self.client.lock();
        let _ = client.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ServerConfig;
    use crate::error::Result;
    use crate::transport::Transport;
    use alloc::string::String;
    use alloc::vec::Vec;

    struct CaptureTransport {
        bodies: Vec<String>,
    }

    impl Transport for CaptureTransport {
        fn send_batch(&mut self, _server: &ServerConfig, body: &[u8]) -> Result<()> {
            self.bodies.push(String::from_utf8_lossy(body).into_owned());
            Ok(())
        }
    }

    #[test]
    fn facade_end_to_end() {
        let client = RemoteLogClient::new(
            ServerConfig::new("192.0.2.10", 8080),
            CaptureTransport { bodies: Vec::new() },
        )
        .with_flush_threshold(2);
        let logger = RemoteLogger::new(client, LevelFilter::Info);

        let args = format_args!("value {n}", n = 42);
        let record = log::Record::builder()
            .level(log::Level::Info)
            .target("test")
            .args(args)
            .build();
        Log::log(&logger, &record);

        // suppressed level: must not be enqueued
        let record = log::Record::builder()
            .level(log::Level::Debug)
            .target("test")
            .args(format_args!("nope"))
            .build();
        Log::log(&logger, &record);

        let args = format_args!("overcurrent");
        let record = log::Record::builder()
            .level(log::Level::Error)
            .target("motor")
            .args(args)
            .build();
        Log::log(&logger, &record);
        // threshold 2 reached by the two accepted records -> auto-flushed

        let guard = logger.client.lock();
        assert_eq!(guard.queued(), 0);
        let bodies = &guard.transport.bodies;
        assert_eq!(bodies.len(), 1);
        assert_eq!(bodies[0].lines().count(), 2);
        assert!(bodies[0].contains("\"msg\":\"value 42\""));
        assert!(bodies[0].contains("\"msg\":\"overcurrent\""));
        assert!(bodies[0].contains("\"target\":\"motor\""));
        assert!(!bodies[0].contains("nope"));
    }
}
