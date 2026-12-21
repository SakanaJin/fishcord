use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

// DMs reuse `channels` (so messages, attachments, reactions, read states all just work), which
// means a channel no longer always belongs to a server. `kind = 'dm'` <=> `server_id IS NULL`.
// `dm_channels` holds the pair, stored ordered (user_a < user_b) so each pair has exactly one row.
const UP: &str = "
ALTER TABLE channels ALTER COLUMN server_id DROP NOT NULL;
ALTER TABLE channels DROP CONSTRAINT channels_kind_check;
ALTER TABLE channels ADD CONSTRAINT channels_kind_check CHECK (kind IN ('text', 'voice', 'category', 'dm'));
ALTER TABLE channels ADD CONSTRAINT channels_dm_scope_check CHECK ((kind = 'dm') = (server_id IS NULL));

CREATE TABLE dm_channels (
    channel_id uuid PRIMARY KEY REFERENCES channels(id) ON DELETE CASCADE,
    user_a     uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    user_b     uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    CHECK (user_a < user_b),
    UNIQUE (user_a, user_b)
);
CREATE INDEX dm_channels_user_b_idx ON dm_channels (user_b);

-- a DM has no server, so its read state can't either
ALTER TABLE read_states ALTER COLUMN server_id DROP NOT NULL;

-- link previews live on the message as JSON (an array of embeds)
ALTER TABLE messages ADD COLUMN embeds jsonb NOT NULL DEFAULT '[]'::jsonb;
";

const DOWN: &str = "
ALTER TABLE messages DROP COLUMN embeds;
DELETE FROM read_states WHERE server_id IS NULL;
ALTER TABLE read_states ALTER COLUMN server_id SET NOT NULL;
DROP TABLE dm_channels;
DELETE FROM channels WHERE kind = 'dm';
ALTER TABLE channels DROP CONSTRAINT channels_dm_scope_check;
ALTER TABLE channels DROP CONSTRAINT channels_kind_check;
ALTER TABLE channels ADD CONSTRAINT channels_kind_check CHECK (kind IN ('text', 'voice', 'category'));
ALTER TABLE channels ALTER COLUMN server_id SET NOT NULL;
";

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(UP).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(DOWN).await?;
        Ok(())
    }
}
