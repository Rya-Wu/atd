//! Windows pipe protocol. Each direction starts with one Hello. Close the
//! transport on any framing or protocol error; never resync on untrusted bytes.
#[cfg(windows)]
pub mod config;
#[cfg(windows)]
pub mod document;
mod messages;
pub use messages::*;

use std::io::{self, Read, Write};
use std::num::NonZeroU32;

pub const VERSION: u16 = 1;
pub const MAX_PAYLOAD: usize = 6 * 1024 * 1024;
pub const MAX_ATTACHMENT: usize = 20 * 1024 * 1024;
// Only service events carry original image bytes. Reserve room for Base64 and metadata.
pub const MAX_EVENT: usize = MAX_ATTACHMENT.div_ceil(3) * 4 + 1024 * 1024;
pub const MAX_QUEUED_BYTES: usize = MAX_EVENT + 4 + MAX_PAYLOAD;

fn invalid(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

/// Supply the peer PID established by the pipe owner, never the message body.
/// OS-level caller verification remains the transport's responsibility.
#[derive(Debug)]
pub struct Receiver {
    role: Role,
    pid: NonZeroU32,
    generation: Id,
    state: State,
}

#[derive(Debug)]
enum State {
    AwaitHello,
    Ready,
    Closed,
}

impl Receiver {
    pub fn new(role: Role, pid: NonZeroU32, generation: Id) -> Self {
        Self {
            role,
            pid,
            generation,
            state: State::AwaitHello,
        }
    }

    pub fn receive(&mut self, mut stream: impl Read) -> io::Result<Envelope> {
        let previous = std::mem::replace(&mut self.state, State::Closed);
        if matches!(previous, State::Closed) {
            return Err(invalid("connection closed"));
        }
        let mut prefix = [0; 4];
        stream.read_exact(&mut prefix)?;
        let length = u32::from_le_bytes(prefix) as usize;
        let limit = if self.role == Role::Service {
            MAX_EVENT
        } else {
            MAX_PAYLOAD
        };
        if !(1..=limit).contains(&length) {
            return Err(invalid("invalid frame length"));
        }
        let mut payload = vec![0; length];
        stream.read_exact(&mut payload)?;
        let frame: Envelope =
            serde_json::from_slice(&payload).map_err(|_| invalid("invalid message"))?;
        if frame.version != VERSION {
            return Err(invalid("unsupported protocol version"));
        }
        if frame.generation != self.generation {
            return Err(invalid("stale generation"));
        }
        match (previous, self.role, &frame.message) {
            (State::AwaitHello, expected, Message::Hello { role, pid })
                if expected == *role && self.pid == *pid => {}
            (State::Ready, Role::Host, Message::Request { action, .. }) => {
                if let Action::Start {
                    model,
                    prompt,
                    resources,
                    ..
                } = action
                    && (model.trim().is_empty()
                        || (prompt.trim().is_empty() && resources.is_empty()))
                {
                    return Err(invalid("empty model or input"));
                }
            }
            (State::Ready, Role::Service, Message::Event { .. } | Message::Error { .. }) => {}
            _ => return Err(invalid("unexpected sender or handshake")),
        }
        self.state = State::Ready;
        Ok(frame)
    }
}

/// A full queue applies backpressure. Never drop an approval or a partial frame.
#[derive(Debug, Default)]
pub struct Outbox {
    bytes: std::collections::VecDeque<u8>,
}

impl Outbox {
    pub fn push(&mut self, message: &Envelope) -> io::Result<()> {
        let mut payload = Vec::new();
        let limit = if matches!(message.message, Message::Event { .. }) {
            MAX_EVENT
        } else {
            MAX_PAYLOAD
        };
        serde_json::to_writer(&mut Limited(&mut payload, limit), message)?;
        if self.bytes.len() + 4 + payload.len() > MAX_QUEUED_BYTES {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        self.bytes.extend((payload.len() as u32).to_le_bytes());
        self.bytes.extend(payload);
        Ok(())
    }

    /// Successful partial writes are removed even if the next write blocks.
    pub fn drain_to(&mut self, mut stream: impl Write) -> io::Result<()> {
        while !self.bytes.is_empty() {
            let n = stream.write(self.bytes.as_slices().0)?;
            if n == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            self.bytes.drain(..n);
        }
        Ok(())
    }
}

struct Limited<'a>(&'a mut Vec<u8>, usize);

impl Write for Limited<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.0.len() + bytes.len() > self.1 {
            return Err(invalid("frame too large"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Local calendar key and minute of day for scheduled text-only tasks.
pub fn local_slot(year: u16, month: u16, day: u16, hour: u16, minute: u16) -> (u64, u64) {
    (
        u64::from(year) * 10000 + u64::from(month) * 100 + u64::from(day),
        u64::from(hour) * 60 + u64::from(minute),
    )
}

pub fn clock_minutes(input: &str) -> Option<u64> {
    let (h, m) = input.split_once(':')?;
    if h.len() != 2 || m.len() != 2 || !h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (hour, minute) = (h.parse::<u64>().ok()?, m.parse::<u64>().ok()?);
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}
