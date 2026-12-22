#![cfg_attr(windows, windows_subsystem = "windows")]
mod backup;
mod payload;
mod progress;

#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod location;
#[cfg(windows)]
mod shutdown;
#[cfg(windows)]
mod surface;
#[cfg(windows)]
mod wizard;
#[cfg(windows)]
fn main() {
    desktop::run();
}

// Exercise the same deployment code in a temporary packaging directory.
#[cfg(not(windows))]
fn main() -> std::io::Result<()> {
    let staging = tempfile::tempdir()?;
    let data = staging.path().join("data");
    if let Some(previous) = std::env::var_os("ATD_PREVIOUS_PAYLOAD") {
        std::fs::create_dir(staging.path().join("current"))?;
        for name in [
            "manifest.json",
            "install.ps1",
            payload::HOST,
            "atd-win-service.exe",
            payload::LOADER,
        ] {
            let source = std::path::Path::new(&previous).join(name);
            if source.exists() {
                std::fs::copy(source, staging.path().join("current").join(name))?;
            }
        }
    }
    let profile = staging.path().join(".piu");
    payload::deploy(staging.path(), &data, &profile, |s| println!("{s}"))?;
    println!(
        "Verified {:?}",
        payload::version(&std::fs::read(
            staging.path().join("current/manifest.json")
        )?)?
    );
    Ok(())
}
