//! Permission bitfield + Discord's overwrite algorithm (pure functions, no DB).
use bitflags::bitflags;

bitflags! {
    /// Stored as BIGINT. Never use bit 63 (signed). Send to clients as a decimal *string*.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Perms: u64 {
        const VIEW_CHANNEL         = 1 << 0;
        const SEND_MESSAGES        = 1 << 1;
        const MANAGE_MESSAGES      = 1 << 2;
        const MENTION_EVERYONE     = 1 << 3;
        const CONNECT_VOICE        = 1 << 4;
        const MANAGE_ROLES         = 1 << 5;
        const MANAGE_CHANNELS      = 1 << 6;
        const MANAGE_SERVER        = 1 << 7;
        const CREATE_INVITE        = 1 << 8;
        const KICK_MEMBERS         = 1 << 9;
        const BAN_MEMBERS          = 1 << 10;
        const READ_MESSAGE_HISTORY = 1 << 11;
        const ATTACH_FILES         = 1 << 12;
        const ADD_REACTIONS        = 1 << 13;
        const MANAGE_EMOJIS        = 1 << 14;
        const ADMINISTRATOR        = 1 << 62;
    }
}

/// What the @everyone role starts with in a new server.
pub fn default_everyone() -> Perms {
    Perms::VIEW_CHANNEL
        | Perms::SEND_MESSAGES
        | Perms::READ_MESSAGE_HISTORY
        | Perms::CREATE_INVITE
        | Perms::CONNECT_VOICE
        | Perms::ATTACH_FILES
        | Perms::ADD_REACTIONS
}

#[derive(Clone, Copy, Debug)]
pub struct Overwrite {
    pub allow: Perms,
    pub deny: Perms,
}

/// Discord's order: base -> @everyone overwrite -> role overwrites (denies OR'd, allows OR'd)
/// -> member overwrite. Lacking VIEW_CHANNEL means nothing else matters.
pub fn apply_overwrites(
    base: Perms,
    everyone: Option<Overwrite>,
    roles: &[Overwrite],
    member: Option<Overwrite>,
) -> Perms {
    if base.contains(Perms::ADMINISTRATOR) {
        return Perms::all();
    }
    let mut p = base;
    if let Some(o) = everyone {
        p = (p & !o.deny) | o.allow;
    }
    let mut allow = Perms::empty();
    let mut deny = Perms::empty();
    for o in roles {
        allow |= o.allow;
        deny |= o.deny;
    }
    p = (p & !deny) | allow;
    if let Some(o) = member {
        p = (p & !o.deny) | o.allow;
    }
    if !p.contains(Perms::VIEW_CHANNEL) {
        return Perms::empty();
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ow(allow: Perms, deny: Perms) -> Overwrite {
        Overwrite { allow, deny }
    }

    #[test]
    fn administrator_bypasses_everything() {
        let base = Perms::ADMINISTRATOR;
        let p = apply_overwrites(base, Some(ow(Perms::empty(), Perms::all())), &[], None);
        assert_eq!(p, Perms::all());
    }

    #[test]
    fn role_allow_beats_everyone_deny() {
        let base = Perms::VIEW_CHANNEL | Perms::SEND_MESSAGES;
        let p = apply_overwrites(
            base,
            Some(ow(Perms::empty(), Perms::SEND_MESSAGES)),
            &[ow(Perms::SEND_MESSAGES, Perms::empty())],
            None,
        );
        assert!(p.contains(Perms::SEND_MESSAGES));
    }

    #[test]
    fn everyone_deny_applies_without_role_allow() {
        let base = Perms::VIEW_CHANNEL | Perms::SEND_MESSAGES;
        let p = apply_overwrites(base, Some(ow(Perms::empty(), Perms::SEND_MESSAGES)), &[], None);
        assert!(!p.contains(Perms::SEND_MESSAGES));
        assert!(p.contains(Perms::VIEW_CHANNEL));
    }

    #[test]
    fn member_overwrite_beats_roles() {
        let base = Perms::VIEW_CHANNEL | Perms::SEND_MESSAGES;
        let p = apply_overwrites(
            base,
            None,
            &[ow(Perms::SEND_MESSAGES, Perms::empty())],
            Some(ow(Perms::empty(), Perms::SEND_MESSAGES)),
        );
        assert!(!p.contains(Perms::SEND_MESSAGES));
    }

    #[test]
    fn across_roles_allow_wins_over_deny() {
        let base = Perms::VIEW_CHANNEL;
        let p = apply_overwrites(
            base,
            None,
            &[
                ow(Perms::empty(), Perms::SEND_MESSAGES),
                ow(Perms::SEND_MESSAGES, Perms::empty()),
            ],
            None,
        );
        assert!(p.contains(Perms::SEND_MESSAGES));
    }

    #[test]
    fn no_view_means_no_permissions() {
        let base = Perms::VIEW_CHANNEL | Perms::SEND_MESSAGES;
        let p = apply_overwrites(base, Some(ow(Perms::empty(), Perms::VIEW_CHANNEL)), &[], None);
        assert_eq!(p, Perms::empty());
    }
}

/// What two people in a DM can do. No MANAGE_* bits: you can only delete your own messages.
pub fn dm_perms() -> Perms {
    Perms::VIEW_CHANNEL | Perms::SEND_MESSAGES | Perms::READ_MESSAGE_HISTORY
        | Perms::ATTACH_FILES | Perms::ADD_REACTIONS
}
