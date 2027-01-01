import { useMemo } from "react";
import type { DmChannelDto, MemberDto } from "@/api/types";
import { AvatarWithStatus, statusText } from "@/components/AvatarWithStatus";
import { useGateway } from "@/gateway/store";
import { Composer } from "@/features/chat/Composer";
import { MessageList } from "@/features/chat/MessageList";
import { useRelationships } from "@/stores/relationships";
import { useSession } from "@/stores/session";
import type { Mentionable } from "@/lib/mentions";

/** A one-to-one conversation. It is a channel like any other, so the message list and composer are the same ones. */
export function DmPane({ dm }: { dm: DmChannelDto }) {
  const me = useSession((s) => s.user);
  const status = useGateway((s) => s.presences[dm.user.id] ?? "offline");
  const blockedByMe = useRelationships((s) => s.items.some((r) => r.user.id === dm.user.id && r.kind === "blocked"));
  const name = dm.user.display_name ?? dm.user.username;

  // the two people who can appear in this conversation, shaped like server members
  const members = useMemo<MemberDto[]>(
    () =>
      [me, dm.user].flatMap((u) =>
        u ? [{ id: u.id, username: u.username, display_name: u.display_name, nickname: null, avatar_key: u.avatar_key, is_bot: u.is_bot, joined_at: u.created_at, role_ids: [] }] : [],
      ),
    [me, dm.user],
  );
  const mentionables = useMemo<Mentionable[]>(
    () => members.map((m) => ({ kind: "user", id: m.id, label: m.display_name ?? m.username, sublabel: m.username, avatarKey: m.avatar_key })),
    [members],
  );

  return (
    <main data-part="main" className="flex min-h-0 min-w-0 flex-col">
      <header data-part="channel-header" className="flex h-12 items-center gap-3 border-b px-4">
        <AvatarWithStatus name={name} avatarKey={dm.user.avatar_key} id={dm.user.id} size={28} status={status} />
        <h1 className="font-semibold">{name}</h1>
        <span className="text-sm text-muted-foreground">{statusText(status)}</span>
      </header>
      <div data-part="chat-body" className="flex min-h-0 min-w-0 flex-1 flex-col">
        <MessageList key={dm.id} channelId={dm.id} members={members} roles={[]} canReact canManage={false} />
        <Composer
          key={"c" + dm.id}
          channelId={dm.id}
          channelName={name}
          label={`Message @${name}`}
          canSend={!blockedByMe}
          disabledReason={blockedByMe ? `You blocked ${name}. Unblock them from the Friends tab to send messages.` : undefined}
          canAttach
          mentionables={mentionables}
        />
      </div>
    </main>
  );
}
