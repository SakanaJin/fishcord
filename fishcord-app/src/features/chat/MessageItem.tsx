import { AlertCircle, Pencil, SmilePlus, Trash2 } from "lucide-react";
import { memo, useRef, useState } from "react";
import { Avatar } from "@/components/Avatar";
import { EmojiPicker } from "@/components/EmojiPicker";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { displayName, memberColor } from "@/lib/members";
import { formatMessageTime } from "@/lib/format";
import { applyMentions, tokensToLabels } from "@/lib/mentions";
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
  /** do you have ADD_REACTIONS / MANAGE_MESSAGES here */
  canReact: boolean;
  canManage: boolean;
  onRetry(nonce: string): void;
  onDiscard(nonce: string): void;
  onReact(messageId: string, emoji: string, add: boolean): void;
  /** these reject with an Error whose message is worth showing */
  onEdit(messageId: string, content: string): Promise<void>;
  onDelete(messageId: string): Promise<void>;
}

const errorText = (e: unknown, fallback: string) => (e instanceof Error ? e.message : fallback);

const toolButton = "rounded p-1.5 text-muted-foreground hover:bg-muted hover:text-foreground";

/**
 * One message. `memo` means React skips re-drawing it unless its props changed, which keeps long
 * channels smooth when a new message arrives (the other rows' props are the same objects as before).
 */
export const MessageItem = memo(function MessageItem({
  row, lookups, roles, selfId, canReact, canManage, onRetry, onDiscard, onReact, onEdit, onDelete,
}: Props) {
  const { message: m, showHeader } = row;
  const author = m.author_id ? lookups.members.get(m.author_id) : undefined;
  const name = author ? displayName(author) : "Deleted user";
  const nonce = m.snowflake_id ?? m.id;
  const mentionsMe = !!selfId && (m.mentions?.users.includes(selfId) || m.mentions_everyone);

  const confirmed = !m.pending && !m.failed;
  const own = !!selfId && m.author_id === selfId;
  const canEdit = confirmed && own;
  const canDelete = confirmed && (own || canManage);
  const showReact = confirmed && canReact;

  // local UI state: which of the little popups/editors is open on THIS message
  const [pickerOpen, setPickerOpen] = useState(false);
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");
  const [editError, setEditError] = useState<string | null>(null);
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const [deleteError, setDeleteError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const editMap = useRef(new Map<string, string>()); // "@Tuna" -> "<@id>" while editing

  function startEdit() {
    // show "@Tuna" instead of "<@3f2a...>" while editing; it's turned back into the token on save
    const { text, map } = tokensToLabels(m.content, (kind, id) => (kind === "user" ? (lookups.members.get(id) ? displayName(lookups.members.get(id)!) : undefined) : lookups.roles.get(id)?.name));
    editMap.current = map;
    setDraft(text);
    setEditError(null);
    setEditing(true);
  }

  async function saveEdit() {
    const next = applyMentions(draft.trim(), editMap.current);
    if (next === m.content) return setEditing(false); // nothing changed
    setBusy(true);
    setEditError(null);
    try {
      await onEdit(m.id, next);
      setEditing(false);
    } catch (e) {
      setEditError(errorText(e, "Couldn't save that."));
    } finally {
      setBusy(false);
    }
  }

  async function confirmDelete() {
    setBusy(true);
    setDeleteError(null);
    try {
      await onDelete(m.id);
      setConfirmingDelete(false);
    } catch (e) {
      setDeleteError(errorText(e, "Couldn't delete that."));
    } finally {
      setBusy(false);
    }
  }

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
      {/* hover toolbar. It stays in the page (just see-through) so keyboard users can reach it and the emoji popup keeps its anchor */}
      {!editing && (showReact || canEdit || canDelete) && (
        <div
          data-part="message-toolbar"
          data-open={pickerOpen}
          className="absolute -top-3 right-4 z-10 flex rounded-md border bg-card shadow-sm opacity-0 group-hover:opacity-100 focus-within:opacity-100 data-[open=true]:opacity-100"
        >
          {showReact && (
            <EmojiPicker open={pickerOpen} onOpenChange={setPickerOpen} onPick={(emoji) => onReact(m.id, emoji, true)}>
              <button type="button" aria-label="Add reaction" title="Add reaction" className={toolButton}>
                <SmilePlus className="h-4 w-4" />
              </button>
            </EmojiPicker>
          )}
          {canEdit && (
            <button type="button" aria-label="Edit message" title="Edit" className={toolButton} onClick={startEdit}>
              <Pencil className="h-4 w-4" />
            </button>
          )}
          {canDelete && (
            <button
              type="button"
              aria-label="Delete message"
              title="Delete"
              className={cn(toolButton, "hover:text-destructive")}
              onClick={() => { setDeleteError(null); setConfirmingDelete(true); }}
            >
              <Trash2 className="h-4 w-4" />
            </button>
          )}
        </div>
      )}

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

        {editing ? (
          <div data-part="message-editor" className="grid gap-1">
            <textarea
              autoFocus
              rows={Math.min(8, Math.max(2, draft.split("\n").length))}
              value={draft}
              disabled={busy}
              maxLength={7777}
              aria-label="Edit message"
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                  e.preventDefault();
                  void saveEdit();
                } else if (e.key === "Escape") {
                  setEditing(false);
                }
              }}
              className="w-full resize-none rounded-md border border-input bg-muted/50 px-3 py-2 text-sm focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
            />
            <p className="text-xs text-muted-foreground">
              escape to <button className="underline" onClick={() => setEditing(false)}>cancel</button> • enter to{" "}
              <button className="underline" onClick={() => void saveEdit()}>save</button>
            </p>
            {editError && <p role="alert" className="text-xs text-destructive">{editError}</p>}
          </div>
        ) : (
          <>
            {m.content && <MessageContent content={m.content} lookups={lookups} selfId={selfId} />}
            {m.edited_at && <span className="text-[10px] text-muted-foreground"> (edited)</span>}
          </>
        )}

        {m.attachments?.length > 0 && (
          <div className="mt-1 grid gap-1">{m.attachments.map((a) => <AttachmentView key={a.id} a={a} />)}</div>
        )}
        {m.embeds && m.embeds.length > 0 && (
          <div className="mt-1 grid gap-1">{m.embeds.map((e) => <EmbedView key={e.url} e={e} />)}</div>
        )}

        {m.reactions && m.reactions.length > 0 && (
          <div data-part="reaction-bar" className="mt-1 flex flex-wrap gap-1">
            {m.reactions.map((r) => (
              <button
                key={r.emoji}
                type="button"
                data-part="reaction"
                data-me={r.me}
                aria-pressed={r.me}
                aria-label={`${r.emoji} ${r.count}`}
                disabled={!confirmed || !canReact}
                onClick={() => onReact(m.id, r.emoji, !r.me)}
                className={cn(
                  "flex items-center gap-1 rounded-md border px-1.5 py-0.5 text-xs disabled:cursor-default",
                  r.me ? "border-primary bg-primary/15" : "bg-muted/50 enabled:hover:bg-muted",
                )}
              >
                <span>{r.emoji}</span>
                <span>{r.count}</span>
              </button>
            ))}
          </div>
        )}

        {m.failed && (
          <div role="alert" className="mt-1 flex items-center gap-2 text-xs text-destructive">
            <AlertCircle className="h-3.5 w-3.5" /> Couldn't send.
            <button className="underline" onClick={() => onRetry(nonce)}>Retry</button>
            <button className="underline" onClick={() => onDiscard(nonce)}>Delete</button>
          </div>
        )}
      </div>

      <Dialog open={confirmingDelete} onOpenChange={setConfirmingDelete}>
        <DialogContent>
          <DialogTitle>Delete this message?</DialogTitle>
          <DialogDescription>This can't be undone.</DialogDescription>
          <p className="max-h-32 overflow-y-auto rounded-md border bg-muted/40 p-2 text-sm break-words whitespace-pre-wrap">
            {m.content || (m.attachments?.length ? `${m.attachments.length} attachment(s)` : "")}
          </p>
          {deleteError && <p role="alert" className="text-sm text-destructive">{deleteError}</p>}
          <div className="flex justify-end gap-2">
            <Button variant="secondary" onClick={() => setConfirmingDelete(false)}>Cancel</Button>
            <Button variant="destructive" disabled={busy} onClick={() => void confirmDelete()}>Delete</Button>
          </div>
        </DialogContent>
      </Dialog>
    </div>
  );
});
