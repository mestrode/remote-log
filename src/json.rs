//! Minimal NDJSON encoding of log entries.
//!
//! Hand-rolled to keep the dependency footprint small on embedded targets.

use crate::entry::Entry;
use alloc::format;
use alloc::string::String;

/// Append s to out as the contents of a JSON string (no quotes).
pub fn append_escaped(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                let n = c as u32;
                out.push_str(&format!("\\u{n:04x}"));
            }
            c => out.push(c),
        }
    }
}

/// Append one entry as a single NDJSON line, including the trailing newline.
pub fn append_entry(out: &mut String, entry: &Entry) {
    out.push_str("{\"seq\":");
    out.push_str(&format!("{}", entry.seq));
    out.push_str(",\"ts\":");
    match entry.timestamp_ms {
        Some(ts) => out.push_str(&format!("{ts}")),
        None => out.push_str("null"),
    }
    out.push_str(",\"level\":\"");
    out.push_str(entry.level.as_str());
    out.push_str("\",\"target\":\"");
    append_escaped(out, &entry.target);
    out.push_str("\",\"msg\":\"");
    append_escaped(out, &entry.message);
    out.push_str("\"}\n");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Level;
    use alloc::string::String;

    fn entry(msg: &str) -> Entry {
        Entry {
            seq: 7,
            timestamp_ms: Some(1700000000000),
            level: Level::Info,
            target: String::from("app"),
            message: String::from(msg),
        }
    }

    #[test]
    fn escapes_special_characters() {
        let mut s = String::new();
        append_escaped(&mut s, "a\"b\\c\nd\te\rf\u{1}g");
        assert_eq!(s, "a\\\"b\\\\c\\nd\\te\\rf\\u0001g");
    }

    #[test]
    fn encodes_entry_line() {
        let mut s = String::new();
        append_entry(&mut s, &entry("boot done"));
        assert_eq!(
            s,
            "{\"seq\":7,\"ts\":1700000000000,\"level\":\"info\",\"target\":\"app\",\"msg\":\"boot done\"}\n"
        );
    }

    #[test]
    fn encodes_null_timestamp() {
        let e = Entry {
            seq: 1,
            timestamp_ms: None,
            level: Level::Warn,
            target: String::from("t"),
            message: String::from("m"),
        };
        let mut s = String::new();
        append_entry(&mut s, &e);
        assert!(s.contains("\"ts\":null"));
    }
}
