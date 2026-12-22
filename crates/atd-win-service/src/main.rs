#[cfg(windows)]
mod channel;
#[cfg(windows)]
mod checklist;
#[cfg(windows)]
mod config;
#[cfg(windows)]
mod engine;
#[cfg(windows)]
mod gateway;
#[cfg(windows)]
mod library;
#[cfg(windows)]
mod maintenance;
#[cfg(windows)]
mod store;
#[cfg(windows)]
mod tools;

#[cfg(not(windows))]
fn main() {
    eprintln!("This service requires Windows x64");
}

#[cfg(windows)]
fn main() -> Result<(), String> {
    if let Some(origin) = std::env::args()
        .nth(1)
        .filter(|s| s.starts_with("chrome-extension://"))
    {
        return tools::browser::native(&origin).map_err(|e| e.to_string());
    }
    if std::env::args().nth(1).as_deref() == Some("--code-mode") {
        return engine::code::worker();
    }
    if std::env::args().nth(1).as_deref() == Some("--document") {
        return tools::document::worker().map_err(|e| e.to_string());
    }
    channel::serve().map_err(|e| e.to_string())
}
