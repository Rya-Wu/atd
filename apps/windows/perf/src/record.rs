use crate::job::Job;
use std::collections::BTreeSet;
use std::io::{self, BufRead, Write};
use std::process::ExitCode;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::Threading::GetActiveProcessorCount;

const PERIOD: Duration = Duration::from_millis(100);

#[derive(Clone, Copy)]
struct Scene {
    name: &'static str,
    limit: usize,
    cpu: Option<f64>,
}

fn scene(name: &str) -> io::Result<Scene> {
    let (name, mb, cpu) = match name {
        "R0" => ("R0", 30, Some(0.1)),
        "R1" => ("R1", 60, Some(0.5)),
        "R2" => ("R2", 100, None),
        "R3" => ("R3", 150, None),
        "R4" => ("R4", 30, Some(0.2)),
        _ => return Err(io::Error::other("expected R0, R1, R2, R3 or R4")),
    };
    Ok(Scene {
        name,
        limit: mb * 1_000_000,
        cpu,
    })
}

fn cpu_ticks(
    info: &windows_sys::Win32::System::JobObjects::JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
) -> i64 {
    info.TotalUserTime + info.TotalKernelTime
}

struct Segment {
    scene: Scene,
    start: Duration,
    ticks: i64,
    peak: usize,
    peak_time: Duration,
    samples: usize,
}

impl Segment {
    fn new(scene: Scene, start: Duration, ticks: i64) -> Self {
        Self {
            scene,
            start,
            ticks,
            peak: 0,
            peak_time: start,
            samples: 0,
        }
    }

    fn finish(&self, time: Duration, ticks: i64, processors: u32) -> bool {
        let elapsed = (time - self.start).as_secs_f64();
        let cpu = (ticks - self.ticks) as f64 / (100_000.0 * elapsed * f64::from(processors));
        eprintln!(
            "{} duration={elapsed:.3}s samples={} peak_bytes={} peak_ms={} cpu_pct={cpu:.5}",
            self.scene.name,
            self.samples,
            self.peak,
            self.peak_time.as_millis()
        );
        self.samples == 0
            || !cpu.is_finite()
            || self.peak >= self.scene.limit
            || self.scene.cpu.is_some_and(|limit| cpu > limit)
    }
}

pub fn run() -> io::Result<ExitCode> {
    let usage = "usage: atd-win-perf R0 SECONDS PROGRAM.exe OUTPUT.csv";
    let [initial, seconds, program, output]: [String; 4] = std::env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| io::Error::other(usage))?;
    let seconds: u32 = seconds
        .parse()
        .ok()
        .filter(|s| *s > 0)
        .ok_or(io::Error::other(usage))?;
    let mut segment = Segment::new(scene(&initial)?, Duration::ZERO, 0);
    // SAFETY: ALL_PROCESSOR_GROUPS is the documented sentinel for all active CPUs.
    let processors = unsafe { GetActiveProcessorCount(u16::MAX) };
    if processors == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut csv = io::BufWriter::new(std::fs::File::create_new(output)?);
    writeln!(
        csv,
        "ms,scene,event,pid,created_filetime,private_ws,private_bytes,job_cpu_100ns,total_processes"
    )?;
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            if tx.send(line.and_then(|s| scene(s.trim()))).is_err() {
                break;
            }
        }
    });

    let mut previous = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut failed = false;
    let mut incomplete = false;
    let mut next = Duration::ZERO;
    let duration = Duration::from_secs(seconds.into());
    let job = Job::launch(program.as_ref(), matches!(initial.as_str(), "R0" | "R4"))?;
    let clock = Instant::now();
    loop {
        std::thread::sleep(next.saturating_sub(clock.elapsed()));
        let now = clock.elapsed();
        let ms = now.as_millis();
        let info = job.accounting()?;
        let ticks = cpu_ticks(&info);
        if now >= next + PERIOD {
            incomplete = true;
            eprintln!("missed sampling deadline at {ms} ms");
            next = now;
        }
        next += PERIOD;
        if let Ok(change) = rx.try_recv() {
            let change = change?;
            failed |= segment.finish(now, ticks, processors);
            segment = Segment::new(change, now, ticks);
        }
        let name = segment.scene.name;
        let mut current = BTreeSet::new();
        let mut resident = 0;
        let mut commit = 0;
        let mut partial = false;
        for id in job.process_ids()? {
            let sample = match job.sample(id) {
                Ok(sample) => sample,
                Err(error) => {
                    incomplete = true;
                    partial = true;
                    writeln!(csv, "{ms},{name},missing,{id},,,,,")?;
                    eprintln!("sample unavailable at {ms} ms for PID {id}: {error}");
                    continue;
                }
            };
            let (pid, birth) = sample.identity;
            current.insert(sample.identity);
            seen.insert(sample.identity);
            let event = if previous.contains(&sample.identity) {
                "sample"
            } else {
                "first_seen"
            };
            writeln!(
                csv,
                "{ms},{name},{event},{pid},{birth},{},{},,",
                sample.resident, sample.committed
            )?;
            resident += sample.resident;
            commit += sample.committed;
        }
        if partial {
            writeln!(
                csv,
                "{ms},{name},incomplete,,,,,{ticks},{}",
                info.TotalProcesses
            )?;
            csv.flush()?;
            if now >= duration || info.ActiveProcesses == 0 {
                segment.finish(now, ticks, processors);
                break;
            }
            continue;
        }
        for (pid, birth) in previous.difference(&current) {
            writeln!(csv, "{ms},{name},gone,{pid},{birth},,,,")?;
        }
        previous = current;
        writeln!(
            csv,
            "{ms},{name},total,,,{resident},{commit},{ticks},{}",
            info.TotalProcesses
        )?;
        csv.flush()?;
        segment.samples += 1;
        if resident > segment.peak {
            segment.peak = resident;
            segment.peak_time = now;
        }
        if now >= duration || info.ActiveProcesses == 0 {
            failed |= segment.finish(now, ticks, processors);
            let total = job.accounting()?.TotalProcesses;
            if seen.len() != total as usize || info.ActiveProcesses == 0 || previous.is_empty() {
                incomplete = true;
                eprintln!("observed {} of {total} processes over {ms} ms", seen.len());
            }
            break;
        }
    }
    Ok(ExitCode::from(if incomplete {
        2
    } else if failed {
        1
    } else {
        0
    }))
}
