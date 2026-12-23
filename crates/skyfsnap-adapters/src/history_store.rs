//! Disk-backed Quick History store (`history.jsonl`) with zero idle RAM footprint.
//! Keeps the most recent N captures (images, scrolling captures, videos) persisted on disk.

use std::fs;
use std::path::PathBuf;

use skyfsnap_application::error::{AppResult, ApplicationError};
use skyfsnap_application::ports::utilities::{HistoryEntry, HistoryStorePort};

pub struct JsonlHistoryStore {
    index_path: PathBuf,
    max_entries: usize,
}

impl JsonlHistoryStore {
    pub fn new(index_path: PathBuf, max_entries: usize) -> Self {
        Self {
            index_path,
            max_entries: max_entries.max(1),
        }
    }

    pub fn default_path() -> PathBuf {
        #[cfg(windows)]
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        #[cfg(target_os = "macos")]
        let base = std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join("Library/Application Support"))
            .unwrap_or_else(|| PathBuf::from("."));
        #[cfg(not(any(windows, target_os = "macos")))]
        let base = PathBuf::from(".");

        base.join("skyfSnap").join("history.jsonl")
    }

    fn read_all(&self) -> AppResult<Vec<HistoryEntry>> {
        if !self.index_path.exists() {
            return Ok(Vec::new());
        }
        let raw = fs::read_to_string(&self.index_path)
            .map_err(|e| ApplicationError::Storage(format!("read history: {e}")))?;
        let mut entries = Vec::new();
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(entry) = parse_jsonl_line(trimmed) {
                entries.push(entry);
            }
        }
        Ok(entries)
    }
}

impl HistoryStorePort for JsonlHistoryStore {
    fn record_capture(&self, entry: HistoryEntry) -> AppResult<()> {
        if let Some(parent) = self.index_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| ApplicationError::Storage(format!("create history dir: {e}")))?;
        }
        let mut entries = self.read_all().unwrap_or_default();
        entries.push(entry);
        if entries.len() > self.max_entries {
            let drop_count = entries.len() - self.max_entries;
            entries.drain(0..drop_count);
        }

        let mut out = String::new();
        for e in &entries {
            out.push_str(&format_jsonl_line(e));
            out.push('\n');
        }
        fs::write(&self.index_path, out)
            .map_err(|e| ApplicationError::Storage(format!("write history: {e}")))
    }

    fn list_recent(&self, limit: usize) -> AppResult<Vec<HistoryEntry>> {
        let entries = self.read_all()?;
        Ok(entries.into_iter().rev().take(limit).collect())
    }
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn unescape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => break,
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn format_jsonl_line(e: &HistoryEntry) -> String {
    format!(
        r#"{{"ts":"{}","w":{},"h":{},"kind":"{}","path":"{}"}}"#,
        escape_json(&e.timestamp),
        e.width,
        e.height,
        escape_json(&e.kind),
        escape_json(&e.file_path.to_string_lossy()),
    )
}

fn extract_str_field(line: &str, key: &str) -> Option<String> {
    let pat = format!("\"{key}\":\"");
    let start = line.find(&pat)? + pat.len();
    let rest = &line[start..];
    let mut escaped = false;
    for (idx, ch) in rest.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(unescape_json(&rest[..idx]));
        }
    }
    None
}

fn extract_u32_field(line: &str, key: &str) -> Option<u32> {
    let pat = format!("\"{key}\":");
    let start = line.find(&pat)? + pat.len();
    let rest = &line[start..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse::<u32>().ok()
}

fn parse_jsonl_line(line: &str) -> Option<HistoryEntry> {
    Some(HistoryEntry {
        timestamp: extract_str_field(line, "ts")?,
        width: extract_u32_field(line, "w")?,
        height: extract_u32_field(line, "h")?,
        kind: extract_str_field(line, "kind")?,
        file_path: PathBuf::from(extract_str_field(line, "path")?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_rolls_over_and_lists_most_recent_first() {
        let dir = std::env::temp_dir().join(format!("skyfsnap_hist_test_{}", std::process::id()));
        let path = dir.join("history.jsonl");
        let _ = fs::remove_file(&path);

        let store = JsonlHistoryStore::new(path.clone(), 3);
        for i in 1..=5u32 {
            store
                .record_capture(HistoryEntry {
                    timestamp: format!("2026-12-23 10:00:0{i}"),
                    width: 800,
                    height: 600,
                    file_path: PathBuf::from(format!("C:\\Pictures\\skyfSnap\\cap_{i}.png")),
                    kind: "image".to_string(),
                })
                .expect("record");
        }

        let recent = store.list_recent(10).expect("list");
        assert_eq!(recent.len(), 3);
        assert_eq!(recent[0].timestamp, "2026-12-23 10:00:05");
        assert_eq!(recent[2].timestamp, "2026-12-23 10:00:03");
        assert_eq!(
            recent[0].file_path,
            PathBuf::from("C:\\Pictures\\skyfSnap\\cap_5.png")
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
