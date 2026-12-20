//! Sparse term-frequency vectors. No embedding service or model weights are required.
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Vector(BTreeMap<[u8; 8], u16>);

impl Vector {
    pub fn from_text(text: &str) -> Self {
        let mut counts = Self::default();
        let mut word = String::new();
        let mut previous = None;
        for c in text.chars().flat_map(char::to_lowercase).chain([' ']) {
            if c.is_ascii_alphanumeric() {
                word.push(c);
                previous = None;
                continue;
            }
            if !word.is_empty() {
                counts.add(&word);
                word.clear();
            }
            // Preserve single-character queries and adjacent CJK terms without
            // requiring a language-specific dictionary on the target machine.
            if c.is_alphanumeric() {
                counts.add(&c.to_string());
                if let Some(last) = previous {
                    counts.add(&format!("{last}{c}"));
                }
                previous = Some(c);
            } else {
                previous = None;
            }
        }
        counts
    }

    fn add(&mut self, token: &str) {
        let mut key = [0; 8];
        key.copy_from_slice(&Sha256::digest(token)[..8]);
        *self.0.entry(key).or_default() += 1;
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.0.len() * 10);
        for (key, count) in &self.0 {
            bytes.extend(key);
            bytes.extend(count.to_le_bytes());
        }
        bytes
    }

    pub fn cosine(&self, bytes: &[u8]) -> f64 {
        let mut dot = 0.;
        let mut norm = 0.;
        for token in bytes.as_chunks::<10>().0 {
            let count = f64::from(u16::from_le_bytes([token[8], token[9]]));
            norm += count * count;
            if let Some(query) = self.0.get(&token[..8]) {
                dot += count * f64::from(*query);
            }
        }
        if dot == 0. {
            return 0.;
        }
        let qnorm: f64 = self.0.values().map(|n| f64::from(*n).powi(2)).sum();
        dot / (norm * qnorm).sqrt()
    }
}
