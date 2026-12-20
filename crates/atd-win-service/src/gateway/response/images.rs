use serde_json::Value;

// Match the host's attachment limit. Even after base64 encoding, an image
// and its JSON envelope fit in a single 6 MiB IPC frame.
const MAX_BYTES: usize = 4_000_000;
const MAX_TOTAL: usize = 8 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Images {
    pub urls: Vec<String>,
    pub rejected: bool,
    bytes: usize,
    pending: String,
    inline: Option<String>,
}

impl Images {
    pub fn read_list(&mut self, items: &[Value]) {
        for item in items {
            if let Some(url) = item["url"].as_str() {
                self.add(url);
            } else {
                self.read(item);
            }
        }
    }

    pub fn read(&mut self, item: &Value) {
        if let Some(url) = item
            .get("image_url")
            .or_else(|| item.as_str().map(|_| item))
        {
            self.add(
                url["url"]
                    .as_str()
                    .or_else(|| url.as_str())
                    .unwrap_or_default(),
            );
        } else if let Some(raw) = item["b64_json"].as_str() {
            let format = if raw.starts_with("/9j/") {
                "jpeg"
            } else if raw.starts_with("UklGR") {
                "webp"
            } else {
                "png"
            };
            self.add(&format!("data:image/{format};base64,{raw}"));
        }
    }

    fn add(&mut self, url: &str) {
        // External references can be copied, never fetched by the service or WebView.
        let external = url.len() <= 8192
            && (url.starts_with("https://") || url.starts_with("http://"))
            && !url.contains(char::is_whitespace)
            && !url.contains(char::is_control);
        if (!external && !supported(url))
            || self.bytes + url.len() > MAX_TOTAL
            || self.urls.len() >= 32
        {
            self.rejected = true;
        } else if !self.urls.iter().any(|known| known == url) {
            self.bytes += url.len();
            self.urls.push(url.to_owned());
        }
    }

    // Hold only a possible inline image marker and its data URL across
    // deltas. Other Markdown continues to stream unchanged to the renderer.
    pub fn filter(&mut self, text: &str) -> String {
        const PREFIX: &str = "(data:image/";
        let mut chunk = std::mem::take(&mut self.pending);
        chunk.push_str(text);
        let mut rest = chunk.as_str();
        let mut shown = String::new();
        while !rest.is_empty() {
            if let Some(data) = &mut self.inline {
                let Some((end, after)) = rest.split_once(')') else {
                    data.push_str(rest);
                    break;
                };
                data.push_str(end);
                if let Some(url) = self.inline.take() {
                    self.add(url.split_ascii_whitespace().next().unwrap_or_default());
                }
                rest = after;
                continue;
            }

            let Some((plain, candidate)) = rest.split_once('!') else {
                shown.push_str(rest);
                break;
            };
            shown.push_str(plain);
            rest = candidate;
            if rest.is_empty() {
                self.pending.push('!');
                break;
            }
            if let Some(label) = rest.strip_prefix('[') {
                let opening = &label[..label.floor_char_boundary(4096)];
                if let Some(end) = opening.find(']') {
                    let suffix = &label[end + 1..];
                    if suffix.starts_with(PREFIX) {
                        shown.push_str(&label[..end]);
                        self.inline = Some(String::new());
                        rest = &suffix[1..];
                        continue;
                    }
                    if PREFIX.starts_with(suffix) {
                        self.pending.push('!');
                        self.pending.push_str(rest);
                        break;
                    }
                } else if label.len() < 4096 && !label.contains('\n') {
                    self.pending.push('!');
                    self.pending.push_str(rest);
                    break;
                }
            }
            shown.push('!');
        }
        shown
    }

    pub fn finish(&mut self) -> String {
        self.rejected |= self.inline.is_some();
        std::mem::take(&mut self.pending)
    }
}

fn supported(url: &str) -> bool {
    let Some((header, body)) = url.split_once(',') else {
        return false;
    };
    if !matches!(
        header,
        "data:image/png;base64" | "data:image/jpeg;base64" | "data:image/webp;base64"
    ) {
        return false;
    }
    let raw = body.trim_end_matches('=');
    let padding = body.len() - raw.len();
    !raw.is_empty()
        && raw.len() % 4 != 1
        && (padding == 0 || padding <= 2 && body.len().is_multiple_of(4))
        && raw.len() * 3 / 4 <= MAX_BYTES
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
}
