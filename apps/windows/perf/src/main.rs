#[cfg(all(windows, target_arch = "x86_64"))]
mod job;
#[cfg(all(windows, target_arch = "x86_64"))]
mod record;

#[cfg(all(windows, target_arch = "x86_64"))]
fn main() -> std::io::Result<std::process::ExitCode> {
    record::run()
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
fn main() -> std::process::ExitCode {
    eprintln!("atd-win-perf requires Windows x64");
    std::process::ExitCode::FAILURE
}
