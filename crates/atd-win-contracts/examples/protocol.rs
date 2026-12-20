//! Read framed messages from stdin, validate and re-encode them to stdout.
use atd_win_contracts::{Outbox, Receiver, Role};
use std::io::{self, BufRead, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let role = match args.next().as_deref() {
        Some("host") => Role::Host,
        Some("service") => Role::Service,
        _ => return Err("usage: protocol host|service PID GENERATION".into()),
    };
    let pid = args.next().ok_or("missing PID")?.parse()?;
    let generation = args.next().ok_or("missing generation")?.parse()?;
    let mut receiver = Receiver::new(role, pid, generation);
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut queue = Outbox::default();
    loop {
        let frame = receiver.receive(&mut input)?;
        queue.push(&frame)?;
        queue.drain_to(&mut output)?;
        output.flush()?;
        if input.fill_buf()?.is_empty() {
            return Ok(());
        }
    }
}
