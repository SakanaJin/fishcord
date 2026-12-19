-- ============================================================
-- Users & auth
-- ============================================================
CREATE TABLE users (
    id            uuid PRIMARY KEY,
    username      text NOT NULL CHECK (char_length(username) BETWEEN 2 AND 32),
    display_name  text,
    bio           text,
    avatar_key    text,
    is_bot        boolean NOT NULL DEFAULT false,
    created_at    timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX users_username_lower_idx ON users (lower(username));

CREATE TABLE user_credentials (
    user_id       uuid PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    email         text NOT NULL UNIQUE,
    password_hash text NOT NULL,
    updated_at    timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX user_credentials_email_lower_idx ON user_credentials (lower(email));

CREATE TABLE user_create_tokens (
    id            uuid PRIMARY KEY,
    email         text NOT NULL,
    token_hash    bytea NOT NULL UNIQUE,
    expires_at    timestamptz NOT NULL
);
CREATE UNIQUE INDEX user_create_tokens_email_lower_idx ON user_create_tokens (lower(email));

CREATE TABLE relationships (
    user_id    uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    other_id   uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    kind       text NOT NULL CHECK (kind IN ('friend', 'pending_out', 'pending_in', 'blocked')),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, other_id),
    CHECK (user_id <> other_id)
);
CREATE INDEX relationships_other_idx ON relationships (other_id);

CREATE TABLE sessions (
    id           uuid PRIMARY KEY,
    user_id      uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash   bytea NOT NULL UNIQUE,          -- store a hash, never the raw token
    user_agent   text,
    created_at   timestamptz NOT NULL DEFAULT now(),
    last_used_at timestamptz NOT NULL DEFAULT now(),
    expires_at   timestamptz NOT NULL
);
CREATE INDEX sessions_user_idx ON sessions (user_id);

-- ============================================================
-- Servers, roles, members
-- ============================================================
CREATE TABLE servers (
    id         uuid PRIMARY KEY,
    owner_id   uuid NOT NULL REFERENCES users(id),   -- RESTRICT: transfer ownership before deleting a user
    name       text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
    icon_key   text,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX servers_owner_idx ON servers (owner_id);

-- The @everyone role MUST have id = servers.id (insert it right after the server).
CREATE TABLE roles (
    id          uuid PRIMARY KEY,
    server_id   uuid NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    name        text NOT NULL,
    color       integer,                                  -- 0xRRGGBB
    permissions bigint NOT NULL DEFAULT 0 CHECK (permissions >= 0),  -- keep bits <= 62
    position    integer NOT NULL DEFAULT 0,               -- higher = more powerful
    created_at  timestamptz NOT NULL DEFAULT now(),
    UNIQUE (server_id, id)                                -- target for composite FKs
);
CREATE INDEX roles_server_idx ON roles (server_id);

-- Per-server profile: nullable overrides fall back to users.* via COALESCE
CREATE TABLE server_members (
    server_id     uuid NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    user_id       uuid NOT NULL REFERENCES users(id)   ON DELETE CASCADE,
    nickname      text,
    joined_at     timestamptz NOT NULL DEFAULT now(),
    timeout_until timestamptz,
    PRIMARY KEY (server_id, user_id)
);
CREATE INDEX server_members_user_idx ON server_members (user_id);

CREATE TABLE member_roles (
    server_id uuid NOT NULL,
    user_id   uuid NOT NULL,
    role_id   uuid NOT NULL,
    PRIMARY KEY (server_id, user_id, role_id),
    FOREIGN KEY (server_id, user_id) REFERENCES server_members(server_id, user_id) ON DELETE CASCADE,
    FOREIGN KEY (server_id, role_id) REFERENCES roles(server_id, id)               ON DELETE CASCADE
);
CREATE INDEX member_roles_role_idx ON member_roles (role_id);

CREATE TABLE bans (
    server_id  uuid NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    user_id    uuid NOT NULL REFERENCES users(id)   ON DELETE CASCADE,
    banned_by  uuid REFERENCES users(id) ON DELETE SET NULL,
    reason     text,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (server_id, user_id)
);

-- ============================================================
-- Channels & permission overwrites
-- ============================================================
CREATE TABLE channels (
    id              uuid PRIMARY KEY,
    server_id       uuid NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    parent_id       uuid REFERENCES channels(id) ON DELETE SET NULL,   -- category
    last_message_id uuid,
    kind            text NOT NULL CHECK (kind IN ('text', 'voice', 'category')),
    name            text NOT NULL CHECK (char_length(name) BETWEEN 1 AND 100),
    topic           text,
    position        integer NOT NULL DEFAULT 0,
    created_at      timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX channels_server_idx ON channels (server_id, position);

-- One row targets either a role or a member (real FKs instead of a polymorphic target_id)
CREATE TABLE channel_overwrites (
    id         uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    channel_id uuid NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    role_id    uuid REFERENCES roles(id) ON DELETE CASCADE,
    user_id    uuid REFERENCES users(id) ON DELETE CASCADE,
    allow      bigint NOT NULL DEFAULT 0 CHECK (allow >= 0),
    deny       bigint NOT NULL DEFAULT 0 CHECK (deny  >= 0),
    CHECK (num_nonnulls(role_id, user_id) = 1),
    CHECK ((allow & deny) = 0)
);
CREATE UNIQUE INDEX channel_overwrites_role_uq ON channel_overwrites (channel_id, role_id) WHERE role_id IS NOT NULL;
CREATE UNIQUE INDEX channel_overwrites_user_uq ON channel_overwrites (channel_id, user_id) WHERE user_id IS NOT NULL;

-- ============================================================
-- Bots & webhooks
-- ============================================================
CREATE TABLE bots (
    user_id    uuid PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,  -- users.is_bot = true
    owner_id   uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash bytea NOT NULL UNIQUE,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE webhooks (
    id         uuid PRIMARY KEY,
    channel_id uuid NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    name       text NOT NULL,
    avatar_key text,
    token_hash bytea NOT NULL UNIQUE,
    created_by uuid REFERENCES users(id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX webhooks_channel_idx ON webhooks (channel_id);

-- ============================================================
-- Messages
-- ============================================================
CREATE TABLE messages (
    id               uuid PRIMARY KEY,                    -- UUIDv7: ordered by creation time
    channel_id       uuid NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    author_id        uuid REFERENCES users(id) ON DELETE SET NULL,
    webhook_id       uuid REFERENCES webhooks(id) ON DELETE SET NULL,
    content          text NOT NULL DEFAULT '' CHECK (char_length(content) <= 4000),
    reply_to_id      uuid REFERENCES messages(id) ON DELETE SET NULL,
    mention_everyone boolean NOT NULL DEFAULT false,
    pinned           boolean NOT NULL DEFAULT false,
    edited_at        timestamptz,
    created_at       timestamptz NOT NULL DEFAULT now()
);
-- the pagination index: WHERE channel_id = $1 AND id < $2 ORDER BY id DESC LIMIT 50
CREATE INDEX messages_channel_id_idx ON messages (channel_id, id DESC);
CREATE INDEX messages_pinned_idx     ON messages (channel_id) WHERE pinned;

-- Server-validated mention lists (written on send; drive badges + notifications)
CREATE TABLE message_user_mentions (
    message_id uuid NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    user_id    uuid NOT NULL REFERENCES users(id)    ON DELETE CASCADE,
    PRIMARY KEY (message_id, user_id)
);
CREATE INDEX message_user_mentions_user_idx ON message_user_mentions (user_id, message_id DESC);

CREATE TABLE message_role_mentions (
    message_id uuid NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    role_id    uuid NOT NULL REFERENCES roles(id)    ON DELETE CASCADE,
    PRIMARY KEY (message_id, role_id)
);

-- ============================================================
-- Attachments (bytes live in object storage; this is metadata)
-- ============================================================
CREATE TABLE attachments (
    id            uuid PRIMARY KEY,
    uploader_id   uuid REFERENCES users(id) ON DELETE SET NULL,
    message_id    uuid REFERENCES messages(id) ON DELETE CASCADE,   -- NULL until attached
    storage_key   text NOT NULL,        -- not unique: content-addressed files can be shared
    thumbnail_key text,
    filename      text NOT NULL,
    content_type  text NOT NULL,
    size_bytes    bigint NOT NULL CHECK (size_bytes >= 0),
    sha256        bytea,
    width         integer,
    height        integer,
    created_at    timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX attachments_message_idx ON attachments (message_id);
CREATE INDEX attachments_sha256_idx  ON attachments (sha256);
CREATE INDEX attachments_storage_idx ON attachments (storage_key);
CREATE INDEX attachments_orphan_idx  ON attachments (created_at) WHERE message_id IS NULL;  -- cleanup job

-- ============================================================
-- Read state & notification settings
-- ============================================================
CREATE TABLE read_states (
    user_id              uuid NOT NULL REFERENCES users(id)    ON DELETE CASCADE,
    channel_id           uuid NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
    server_id            uuid NOT NULL REFERENCES servers(id)  ON DELETE CASCADE,
    last_read_message_id uuid,
    mention_count        integer NOT NULL DEFAULT 0 CHECK (mention_count >= 0),
    PRIMARY KEY (user_id, channel_id)
);

-- channel_id NULL = server-wide default; a row with channel_id = per-channel override
CREATE TABLE notification_settings (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id     uuid NOT NULL REFERENCES users(id)   ON DELETE CASCADE,
    server_id   uuid NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    channel_id  uuid REFERENCES channels(id) ON DELETE CASCADE,
    level       text NOT NULL DEFAULT 'mentions' CHECK (level IN ('all', 'mentions', 'none')),
    muted_until timestamptz
);
CREATE UNIQUE INDEX notification_settings_uq
    ON notification_settings (user_id, server_id, COALESCE(channel_id, '00000000-0000-0000-0000-000000000000'::uuid));

-- ============================================================
-- Invites
-- ============================================================
CREATE TABLE invites (
    code       text PRIMARY KEY,
    server_id  uuid NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    channel_id uuid REFERENCES channels(id) ON DELETE SET NULL,
    inviter_id uuid REFERENCES users(id) ON DELETE SET NULL,
    max_uses   integer CHECK (max_uses IS NULL OR max_uses > 0),
    uses       integer NOT NULL DEFAULT 0 CHECK (uses >= 0),
    expires_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX invites_server_idx ON invites (server_id);

CREATE TABLE message_reactions (
    message_id uuid NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    user_id    uuid NOT NULL REFERENCES users(id)    ON DELETE CASCADE,
    emoji      text NOT NULL,   -- a unicode emoji like '👍', or 'custom:<emoji uuid>'
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (message_id, user_id, emoji)
);
CREATE INDEX message_reactions_msg_idx ON message_reactions (message_id, emoji);

CREATE TABLE emojis (
    id         uuid PRIMARY KEY,
    server_id  uuid NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    name       text NOT NULL CHECK (name ~ '^[A-Za-z0-9_]{2,32}$'),
    storage_key text NOT NULL,
    animated   boolean NOT NULL DEFAULT false,
    created_by uuid REFERENCES users(id) ON DELETE SET NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (server_id, name)
);