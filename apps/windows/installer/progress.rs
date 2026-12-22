use std::fmt;

pub struct Progress {
    pub stage: &'static str,
    pub detail: String,
    pub percent: Option<u8>,
}

impl Progress {
    pub fn step(stage: &'static str) -> Self {
        Self {
            stage,
            detail: String::new(),
            percent: None,
        }
    }
}

// The native fallback dialog and log use the same counters as the WebView.
impl fmt::Display for Progress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.stage)?;
        if let Some(value) = self.percent {
            write!(f, "  {value}%")?;
        }
        if !self.detail.is_empty() {
            write!(f, "  {}", self.detail)?;
        }
        Ok(())
    }
}
