#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("Atd Win requires Windows 10 x64");
}

#[cfg(windows)]
mod client;
#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod transport;

#[cfg(windows)]
fn main() {
    if let Err(error) = desktop::run() {
        desktop::alert(std::ptr::null_mut(), &error.to_string());
    }
}
