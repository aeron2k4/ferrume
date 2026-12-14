use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// Keep one handle per instance in the manager and install a clone in its VM.
/// Selecting that handle filters output without parsing guest-controlled text.
#[derive(Clone, Debug)]
pub struct InstanceLog {
    label: Arc<str>,
    bytes: Arc<Mutex<VecDeque<u8>>>,
}

const MAX_BYTES: usize = 64 * 1024;

impl InstanceLog {
    #[must_use]
    pub fn new(label: impl ToString) -> Self {
        Self {
            label: label.to_string().into(),
            bytes: Arc::default(),
        }
    }

    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Retain the newest 64 KiB even if a MIDlet never emits a newline.
    pub fn append(&self, bytes: &[u8]) {
        let tail = &bytes[bytes.len().saturating_sub(MAX_BYTES)..];
        let mut buffer = self.bytes.lock().unwrap();
        let discard = (buffer.len() + tail.len()).saturating_sub(MAX_BYTES);
        buffer.drain(..discard);
        buffer.extend(tail);
    }

    /// Non-destructive view including a final partial line. Decode after joining
    /// fragments so PrintStream.write(int) can build multibyte characters.
    #[must_use]
    pub fn snapshot(&self) -> String {
        let bytes: Vec<u8> = self.bytes.lock().unwrap().iter().copied().collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_handles_isolate_fragmented_output_across_workers() {
        let first = InstanceLog::new(1);
        let second = InstanceLog::new(2);
        let worker = first.clone();
        let thread = std::thread::spawn(move || {
            for byte in "máy 1\n".bytes() {
                worker.append(&[byte]);
            }
        });
        second.append(b"other");
        thread.join().unwrap();
        assert_eq!(first.label(), "1");
        assert_eq!(first.snapshot(), "máy 1\n");
        assert_eq!(second.snapshot(), "other");
    }

    #[test]
    fn oversized_writes_keep_the_latest_bytes() {
        let log = InstanceLog::new("test");
        log.append(b"old");
        log.append(&vec![b'x'; MAX_BYTES + 1]);
        log.append(b"end");
        assert_eq!(log.snapshot(), "x".repeat(MAX_BYTES - 3) + "end");
    }
}
