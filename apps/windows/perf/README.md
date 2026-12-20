# Windows resource capture

Build on Windows x64 with the repository Rust toolchain and the MSVC SDK.
The collector uses [private working set bytes](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex2).
On Windows 10 22H2 install the September 2023 cumulative update or later.

From the repository root, build the collector and protocol example.

```powershell
cargo build --locked --release -p atd-win-perf
cargo build --locked --release -p atd-win-contracts --example protocol
```

## Record a session

Use a fresh output filename. Replace the example path with a trusted executable.
The collector starts a new instance with `--tray` for R0 and R4, assigns it to a Windows
job before resuming it, and leaves it running when capture ends. Close existing
instances first. An application that forwards to another instance outside the
job cannot be measured this way.

```powershell
.\target\release\atd-win-perf.exe R0 900 'C:\Example\Atd.exe' .\tray.csv
```

The arguments are the initial scene, duration in seconds, executable, and CSV
path. Type a new scene and press Enter to mark a transition at the next sample.
R0 is tray only, R1 idle panel, R2 conversation, R3 active work and R4 idle
automation. The marker applies immediately without an automatic grace period.
Record the actual transition separately when checking the one-second release
deadline. A manual marker cannot establish UI latency.

The collector samples every 100 ms. Use the total row for each sample to
compute peak private working set. Never sum independent process peaks. A
process is identified by PID and creation FILETIME. First seen and gone
are observations, not exact start and exit times. Job CPU includes exited
children. The summary on stderr reports each segment's peak and CPU share.

- Exit 0 means the observed segments stayed within budget.
- Exit 1 indicates a limit violation or an error. An error without a complete
  summary invalidates the capture.
- Exit 2 indicates missing coverage, including a skipped sampling interval,
  early exit or a mismatch with the job's lifetime process count.

Sampling cannot rule out shorter spikes. Repeat incomplete captures. Report
external model services separately. Record idle scenarios for 15 minutes each.

## Inspect the pipe protocol

The protocol example accepts the expected sender role, PID and generation as
arguments. Feed it binary stdin using a byte-preserving stream. Each frame is
a four-byte little-endian length and a UTF-8 JSON envelope. The first message
must be a hello. The example writes validated frames to stdout. For example,
the following payload expects arguments `host 42 1` and still needs its length
prefix.

```json
{"version":1,"generation":1,"request_id":1,"message":{"kind":"hello","role":"host","pid":42}}
```

The example checks protocol consistency only. The future pipe owner must
authenticate the OS peer independently before constructing the receiver.
