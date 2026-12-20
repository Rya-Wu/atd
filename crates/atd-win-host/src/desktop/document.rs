use super::*;
pub(super) mod files;
const MAX_UNITS: usize = 512 * 1024;
pub(super) struct Workspace {
    pub title: String,
    pub body: String,
}
fn normalize(s: &str) -> String {
    s.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n")
}
