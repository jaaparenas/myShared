//! Small validation and time helpers shared by host, guest and UI bridge.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::ErrorCode;
use crate::limits::{MAX_NICK_CHARS, MAX_TEXT_CHARS};

/// Unix time in milliseconds.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| u64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

/// Constant-time byte comparison (length leaks, contents do not).
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Trimmed nickname with 1..=32 chars and no control characters.
pub fn normalize_nickname(s: &str) -> Option<String> {
    let t = s.trim();
    let n = t.chars().count();
    if n == 0 || n > MAX_NICK_CHARS || t.chars().any(char::is_control) {
        return None;
    }
    Some(t.to_string())
}

/// Trimmed message text; empty → `None`, too long → `TextTooLong`.
pub fn normalize_text(s: &str) -> Result<Option<String>, ErrorCode> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(None);
    }
    if t.chars().count() > MAX_TEXT_CHARS {
        return Err(ErrorCode::TextTooLong);
    }
    Ok(Some(t.to_string()))
}

/// 1..=64 bytes of ASCII alphanumerics or `-`.
pub fn valid_client_msg_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ct_eq_same() {
        assert!(ct_eq(b"secret", b"secret"));
    }

    #[test]
    fn ct_eq_different() {
        assert!(!ct_eq(b"secret", b"secreT"));
    }

    #[test]
    fn ct_eq_different_len() {
        assert!(!ct_eq(b"secret", b"secret!"));
        assert!(ct_eq(b"", b""));
    }

    #[test]
    fn nickname_trims() {
        assert_eq!(normalize_nickname("  Ana  ").as_deref(), Some("Ana"));
    }

    #[test]
    fn nickname_rejects_empty() {
        assert!(normalize_nickname("").is_none());
        assert!(normalize_nickname("   ").is_none());
    }

    #[test]
    fn nickname_emoji_is_one_char() {
        assert_eq!(normalize_nickname("🦊").as_deref(), Some("🦊"));
    }

    #[test]
    fn nickname_32_chars_ok() {
        let n = "a".repeat(32);
        assert_eq!(normalize_nickname(&n).as_deref(), Some(n.as_str()));
    }

    #[test]
    fn nickname_33_chars_rejected() {
        assert!(normalize_nickname(&"a".repeat(33)).is_none());
    }

    #[test]
    fn nickname_rejects_control_chars() {
        assert!(normalize_nickname("a\u{0}b").is_none());
        assert!(normalize_nickname("a\nb").is_none());
    }

    #[test]
    fn text_empty_is_none() {
        assert_eq!(normalize_text("   "), Ok(None));
        assert_eq!(normalize_text(""), Ok(None));
    }

    #[test]
    fn text_trims() {
        assert_eq!(normalize_text("  hi  "), Ok(Some("hi".to_string())));
    }

    #[test]
    fn text_8000_chars_ok() {
        let t = "a".repeat(MAX_TEXT_CHARS);
        assert_eq!(normalize_text(&t), Ok(Some(t)));
    }

    #[test]
    fn text_8001_chars_rejected() {
        let t = "a".repeat(MAX_TEXT_CHARS + 1);
        assert_eq!(normalize_text(&t), Err(ErrorCode::TextTooLong));
    }

    #[test]
    fn client_msg_id_valid() {
        assert!(valid_client_msg_id("a"));
        assert!(valid_client_msg_id("abc-DEF-123"));
        assert!(valid_client_msg_id(&"x".repeat(64)));
        // A UUID v4, as produced by the frontend.
        assert!(valid_client_msg_id("3f2504e0-4f89-41d3-9a0c-0305e82c3301"));
    }

    #[test]
    fn client_msg_id_rejects_empty_and_long() {
        assert!(!valid_client_msg_id(""));
        assert!(!valid_client_msg_id(&"x".repeat(65)));
    }

    #[test]
    fn client_msg_id_rejects_bad_chars() {
        assert!(!valid_client_msg_id("a b"));
        assert!(!valid_client_msg_id("a_b"));
        assert!(!valid_client_msg_id("a.b"));
        assert!(!valid_client_msg_id("ñ"));
    }
}
