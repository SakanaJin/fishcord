import { AlertCircle } from "lucide-react";
import { memo } from "react";
import { Avatar } from "@/components/Avatar";
import { displayName, memberColor } from "@/lib/members";
import { formatMessageTime } from "@/lib/format";
import { cn } from "@/lib/utils";
import type { Row } from "@/lib/messages";
import { AttachmentView, EmbedView } from "./Attachments";
import { MessageContent, type Lookups } from "./MessageContent";
import type { RoleDto } from "@/api/types";

interface Props {
  row: Row;
  lookups: Lookups;
  roles: RoleDto[];
  selfId: string | null;
  onRetry(nonce: string): void;
  onDiscard(nonce: string): void;
}

/**
 * One message. `memo` means React skips re-drawing it unless its props changed, which keeps long
 * channels smooth when a new message arrives (the other rows' props are the same objects as before).
 */
export const MessageItem = memo(function MessageItem({ row, lookups, roles, selfId, onRetry, onDiscard }: Props) {
  const { message: m, showHeader } = row;
  const author = m.author_id ? lookups.members.get(m.author_id) : undefined;
  const name = author ? displayName(author) : "Deleted user";
  const nonce = m.snowflake_id ?? m.id;
  const mentionsMe = !!selfId && (m.mentions?.users.includes(selfId) || m.mentions_everyone);

  return (
    <div
      data-part="message"
      data-header={showHeader}
      data-pending={!!m.pending}
      data-failed={!!m.failed}
      data-mentions-me={!!mentionsMe}
      className={cn(
        "group relative flex gap-3 px-4 py-0.5 hover:bg-muted/40",
        showHeader && "mt-3",
        mentionsMe && "bg-primary/10 hover:bg-primary/15",
        m.pending && "opacity-60",
      )}
    >
      <div className="w-10 shrink-0">
        {showHeader ? (
          <Avatar name={name} avatarKey={author?.avatar_key} id={m.author_id ?? undefined} size={40} />
        ) : (
          <span className="invisible pt-1 text-[10px] text-muted-foreground group-hover:visible">{formatMessageTime(m.created_at).slice(-5)}</span>
        )}
      </div>
      <div className="min-w-0 flex-1">
        {showHeader && (
          <div className="flex items-baseline gap-2">
            <span data-part="message-author" className="font-medium" style={{ color: author ? memberColor(author, roles) : undefined }}>
              {name}
            </span>
            <time dateTime={m.created_at} className="text-xs text-muted-foreground">{formatMessageTime(m.created_at)}</time>
          </div>
        )}
        {m.content && <MessageContent content={m.content} lookups={lookups} selfId={selfId} />}
        {m.edited_at && <span className="text-[10px] text-muted-foreground"> (edited)</span>}
        {m.attachments?.length > 0 && (
          <div className="mt-1 grid gap-1">{m.attachments.map((a) => <AttachmentView key={a.id} a={a} />)}</div>
        )}
        {m.embeds && m.embeds.length > 0 && (
          <div className="mt-1 grid gap-1">{m.embeds.map((e) => <EmbedView key={e.url} e={e} />)}</div>
        )}
        {m.failed && (
          <div role="alert" className="mt-1 flex items-center gap-2 text-xs text-destructive">
            <AlertCircle className="h-3.5 w-3.5" /> Couldn't send.
            <button className="underline" onClick={() => onRetry(nonce)}>Retry</button>
            <button className="underline" onClick={() => onDiscard(nonce)}>Delete</button>
          </div>
        )}
      </div>
    </div>
  );
});
