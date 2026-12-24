//! Zero-dependency pure-Rust PII & Secret scanner for 1-Click Smart Redact.
//!
//! Runs in O(n) linear time over OCR word bounding boxes (0 KB regex crate bloat!) to locate
//! emails, Vietnamese/international phone numbers, IPv4 addresses, JWTs, API keys, and
//! 16-digit card numbers so the Preview Editor can auto-blur them with one click.

use crate::geometry::Rect;
use crate::i18n::tr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PiiKind {
    Email,
    Phone,
    Ipv4,
    Jwt,
    ApiKey,
    CardNumber,
}

impl PiiKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Email => "Email",
            Self::Phone => tr("SĐT", "Phone"),
            Self::Ipv4 => "IPv4",
            Self::Jwt => "JWT",
            Self::ApiKey => "API Key",
            Self::CardNumber => tr("Số thẻ", "Card number"),
        }
    }
}

/// Word recognized by native OS OCR alongside its pixel bounding rectangle in the image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrWordBox {
    pub text: String,
    pub bounds: Rect,
}

/// A detected sensitive region ready to be converted into an undoable `AnnotationShape::Blur`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SensitiveRegion {
    pub bounds: Rect,
    pub kind: PiiKind,
}

/// Scan OCR word boxes and return padded bounding rects for all detected secrets/PII.
pub fn detect_sensitive_regions(
    words: &[OcrWordBox],
    image_width: u32,
    image_height: u32,
) -> Vec<SensitiveRegion> {
    let mut results = Vec::new();
    let mut skip_next = 0usize;

    for i in 0..words.len() {
        if skip_next > 0 {
            skip_next -= 1;
            continue;
        }
        let cleaned = trim_punctuation(&words[i].text);
        if cleaned.is_empty() {
            continue;
        }

        // Check `Bearer <token>` two-word secret sequence first.
        if cleaned.eq_ignore_ascii_case("bearer") && i + 1 < words.len() {
            let next_clean = trim_punctuation(&words[i + 1].text);
            if next_clean.len() >= 12 {
                let b = pad_rect(words[i + 1].bounds, 4, image_width, image_height);
                results.push(SensitiveRegion {
                    bounds: b,
                    kind: PiiKind::ApiKey,
                });
                skip_next = 1;
                continue;
            }
        }

        if let Some(kind) = classify_token(cleaned) {
            results.push(SensitiveRegion {
                bounds: pad_rect(words[i].bounds, 4, image_width, image_height),
                kind,
            });
            continue;
        }

        // Check 2- or 3-word split phone numbers (e.g. `0912 345 678` or `+84 912 345 678`)
        // or 4-word split 16-digit card numbers (`4111 2222 3333 4444`).
        if let Some((span, kind)) = check_multi_word_numeric(words, i) {
            let mut merged = words[i].bounds;
            for w in &words[i + 1..i + span] {
                merged = union_rect(merged, w.bounds);
            }
            results.push(SensitiveRegion {
                bounds: pad_rect(merged, 4, image_width, image_height),
                kind,
            });
            skip_next = span - 1;
        }
    }

    results
}

/// Classify a single trimmed token into a `PiiKind` if it matches a sensitive pattern.
pub fn classify_token(token: &str) -> Option<PiiKind> {
    if is_jwt(token) {
        return Some(PiiKind::Jwt);
    }
    if is_api_key(token) {
        return Some(PiiKind::ApiKey);
    }
    if is_email(token) {
        return Some(PiiKind::Email);
    }
    if is_ipv4(token) {
        return Some(PiiKind::Ipv4);
    }
    if is_card_number(token) {
        return Some(PiiKind::CardNumber);
    }
    if is_phone(token) {
        return Some(PiiKind::Phone);
    }
    None
}

fn trim_punctuation(s: &str) -> &str {
    s.trim_matches(|c: char| {
        matches!(
            c,
            ',' | ';' | '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | ':' | '`'
        )
    })
}

fn is_email(s: &str) -> bool {
    let Some((local, domain)) = s.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.len() < 4 || domain.contains('@') {
        return false;
    }
    if !local
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"._%+-".contains(&b))
    {
        return false;
    }
    let Some((host, tld)) = domain.rsplit_once('.') else {
        return false;
    };
    !host.is_empty()
        && tld.len() >= 2
        && tld.bytes().all(|b| b.is_ascii_alphabetic())
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
}

fn is_ipv4(s: &str) -> bool {
    // Allow optional `:port` suffix (e.g. `192.168.1.10:8080`)
    let ip_part = s.split(':').next().unwrap_or(s);
    let mut count = 0usize;
    for part in ip_part.split('.') {
        count += 1;
        if count > 4 || part.is_empty() || part.len() > 3 {
            return false;
        }
        if part.parse::<u8>().is_err() {
            return false;
        }
    }
    count == 4
}

fn is_jwt(s: &str) -> bool {
    if !s.starts_with("eyJ") || s.len() < 24 {
        return false;
    }
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 3 && parts[0].len() >= 8 && parts[1].len() >= 8
}

fn is_api_key(s: &str) -> bool {
    if s.len() < 12 {
        return false;
    }
    const PREFIXES: &[&str] = &[
        "sk-",
        "sk_live_",
        "sk_test_",
        "pk_live_",
        "pk_test_",
        "ghp_",
        "gho_",
        "ghu_",
        "github_pat_",
        "AKIA",
        "AIza",
        "xoxb-",
        "xoxp-",
        "glpat-",
        "SG.",
    ];
    PREFIXES.iter().any(|p| s.starts_with(p))
}

fn is_phone(s: &str) -> bool {
    if !s
        .bytes()
        .all(|b| b.is_ascii_digit() || b"+-.() ".contains(&b))
    {
        return false;
    }
    let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() < 9 || digits.len() > 13 {
        return false;
    }
    // Vietnamese mobile/landline (`03x/05x/07x/08x/09x/02x` or `+84...`) or international `+...`
    s.starts_with('+')
        || (digits.len() == 10 && digits.starts_with('0'))
        || (digits.len() == 11 && digits.starts_with("84"))
        || (digits.len() == 10 && (s.contains('-') || s.contains('.')))
}

fn is_card_number(s: &str) -> bool {
    if !s.bytes().all(|b| b.is_ascii_digit() || b"- ".contains(&b)) {
        return false;
    }
    let digits: usize = s.bytes().filter(|b| b.is_ascii_digit()).count();
    digits == 16 && (s.starts_with('4') || s.starts_with('5') || s.starts_with('3'))
}

fn check_multi_word_numeric(words: &[OcrWordBox], start: usize) -> Option<(usize, PiiKind)> {
    // Check 4 groups of 4 digits -> 16-digit card number
    if start + 4 <= words.len() {
        let joined: String = words[start..start + 4]
            .iter()
            .map(|w| trim_punctuation(&w.text))
            .collect::<Vec<_>>()
            .join(" ");
        if is_card_number(&joined) {
            return Some((4, PiiKind::CardNumber));
        }
    }
    // Check 3-word or 2-word split phone number (e.g. `0912 345 678` or `+84 912 345 678`)
    for span in [4usize, 3, 2] {
        if start + span <= words.len() {
            let parts: Vec<&str> = words[start..start + span]
                .iter()
                .map(|w| trim_punctuation(&w.text))
                .collect();
            // Every part must be mostly numeric/phone punctuation
            if !parts.iter().all(|p| {
                !p.is_empty()
                    && p.bytes()
                        .all(|b| b.is_ascii_digit() || b"+-.()".contains(&b))
            }) {
                continue;
            }
            let joined = parts.join(" ");
            if is_phone(&joined) {
                return Some((span, PiiKind::Phone));
            }
        }
    }
    None
}

fn union_rect(a: Rect, b: Rect) -> Rect {
    let left = a.x.min(b.x);
    let top = a.y.min(b.y);
    let right = a.right().max(b.right());
    let bottom = a.bottom().max(b.bottom());
    Rect::new(left, top, (right - left) as u32, (bottom - top) as u32)
}

fn pad_rect(r: Rect, pad: i32, max_w: u32, max_h: u32) -> Rect {
    let left = (r.x - pad).max(0);
    let top = (r.y - pad).max(0);
    let right = (r.right() + pad).min(max_w as i32);
    let bottom = (r.bottom() + pad).min(max_h as i32);
    Rect::new(
        left,
        top,
        (right - left).max(1) as u32,
        (bottom - top).max(1) as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wb(text: &str, x: i32) -> OcrWordBox {
        OcrWordBox {
            text: text.to_string(),
            bounds: Rect::new(x, 10, 80, 20),
        }
    }

    #[test]
    fn classifies_all_sensitive_secret_types() {
        assert_eq!(classify_token("admin@skyfsnap.dev"), Some(PiiKind::Email));
        assert_eq!(classify_token("0912345678"), Some(PiiKind::Phone));
        assert_eq!(classify_token("+84912345678"), Some(PiiKind::Phone));
        assert_eq!(classify_token("192.168.1.42:8080"), Some(PiiKind::Ipv4));
        assert_eq!(
            classify_token("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.abc12345678"),
            Some(PiiKind::Jwt)
        );
        assert_eq!(
            classify_token("sk-proj-1234567890abcdef"),
            Some(PiiKind::ApiKey)
        );
        assert_eq!(
            classify_token("ghp_1234567890abcdef1234"),
            Some(PiiKind::ApiKey)
        );
        assert_eq!(classify_token("hello_world"), None);
        assert_eq!(classify_token("2026"), None);
    }

    #[test]
    fn detects_single_and_multi_word_secrets_with_padding() {
        let words = vec![
            wb("Contact:", 10),
            wb("dev@company.vn,", 100),
            wb("0912", 200),
            wb("345", 290),
            wb("678", 380),
            wb("Bearer", 470),
            wb("super_secret_token_999", 560),
        ];

        let regions = detect_sensitive_regions(&words, 800, 200);
        assert_eq!(regions.len(), 3);
        assert_eq!(regions[0].kind, PiiKind::Email);
        assert_eq!(regions[1].kind, PiiKind::Phone);
        assert!(regions[1].bounds.width > 200);
        assert_eq!(regions[2].kind, PiiKind::ApiKey);
    }
}
