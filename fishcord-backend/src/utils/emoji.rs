//! Validation for the strings stored in `message_reactions.emoji`.
//!
//! The server never keeps a list of unicode emoji: a reaction is either the emoji character(s)
//! themselves, or `custom:<uuid>` pointing at a row in `emojis`. This is a sanity check (right
//! size, no letters or whitespace), not a registry, so it keeps garbage out without needing to be
//! updated every time Unicode adds an emoji.
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq)]
pub enum ReactionEmoji {
    Unicode(String),
    Custom(Uuid),
}

pub fn looks_like_emoji(s: &str) -> bool {
    if s.is_empty() || s.len() > 64 || s.chars().count() > 16 {
        return false;
    }
    let keycap = s.contains('\u{20E3}'); // 1️⃣ is '1' + FE0F + 20E3
    s.chars().all(|c| {
        if c.is_control() || c.is_whitespace() {
            return false;
        }
        if c.is_ascii_digit() || c == '#' || c == '*' {
            return keycap;
        }
        if c.is_ascii() {
            return false; // letters and other ASCII punctuation
        }
        true
    })
}

pub fn parse_reaction_emoji(raw: &str) -> Option<ReactionEmoji> {
    if let Some(rest) = raw.strip_prefix("custom:") {
        return Uuid::parse_str(rest).ok().map(ReactionEmoji::Custom);
    }
    looks_like_emoji(raw).then(|| ReactionEmoji::Unicode(raw.to_string()))
}

/// Custom emoji names: 2-32 chars, letters/digits/underscore (matches the DB CHECK).
pub fn valid_emoji_name(name: &str) -> bool {
    (2..=32).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_real_emoji() {
        for e in ["👍", "❤️", "😔", "👨\u{200D}👩\u{200D}👧", "🇺🇸", "1\u{FE0F}\u{20E3}", "#\u{FE0F}\u{20E3}"] {
            assert!(looks_like_emoji(e), "{e:?} should be accepted");
        }
    }

    #[test]
    fn rejects_text_and_junk() {
        for e in ["", "a", "hello", "1", "<script>", " ", "👍 ", "👍\n", "#", &"👍".repeat(17)] {
            assert!(!looks_like_emoji(e), "{e:?} should be rejected");
        }
    }

    #[test]
    fn parses_custom_and_unicode() {
        let id = Uuid::now_v7();
        assert_eq!(parse_reaction_emoji(&format!("custom:{id}")), Some(ReactionEmoji::Custom(id)));
        assert_eq!(parse_reaction_emoji("custom:nope"), None);
        assert_eq!(parse_reaction_emoji("👍"), Some(ReactionEmoji::Unicode("👍".into())));
        assert_eq!(parse_reaction_emoji("nope"), None);
    }

    #[test]
    fn emoji_names() {
        assert!(valid_emoji_name("pepe_sad"));
        assert!(!valid_emoji_name("a"));
        assert!(!valid_emoji_name("has space"));
        assert!(!valid_emoji_name("dash-ed"));
    }
}
