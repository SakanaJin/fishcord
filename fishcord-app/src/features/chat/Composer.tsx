import { FileText, Paperclip, X } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { chatApi } from "@/api/chat";
import type { AttachmentDto } from "@/api/types";
import { Avatar } from "@/components/Avatar";
import { applyMentions, filterMentionables, findMentionQuery, mentionToken, type Mentionable } from "@/lib/mentions";
import { useMessages } from "@/stores/messages";
import { useSession } from "@/stores/session";

const MAX_FILES = 10; // the server's limit per message
const MAX_BYTES = 25 * 1024 * 1024; // the server's limit per file

const kb = (n: number) => (n >= 1_048_576 ? `${(n / 1_048_576).toFixed(1)} MB` : `${Math.max(1, Math.round(n / 1024))} KB`);

/** A file the user picked. It uploads right away; sending the message just refers to it by id. */
interface Picked {
  key: string;
  name: string;
  size: number;
  status: "uploading" | "done" | "error";
  attachment?: AttachmentDto;
  error?: string;
}

/**
 * The input bar. Enter sends, Shift+Enter makes a new line. Files: button, drag-and-drop or paste.
 * Typing @ offers the people (and, if allowed, roles and @everyone) in `mentionables`.
 */
export function Composer({ channelId, channelName, canSend, canAttach, mentionables = [], label, disabledReason }: {
  channelId: string;
  channelName: string;
  canSend: boolean;
  canAttach: boolean;
  mentionables?: Mentionable[];
  /** the box's name and placeholder; defaults to "Message #channel" */
  label?: string;
  /** shown in place of the placeholder when sending is turned off */
  disabledReason?: string;
}) {
  const target = label ?? `Message #${channelName}`;
  const [text, setText] = useState("");
  const [caret, setCaret] = useState(0);
  const [active, setActive] = useState(0); // highlighted row in the @ list
  const [dismissedAt, setDismissedAt] = useState<number | null>(null); // Escape closes the list for this @ only
  const mentionMap = useRef(new Map<string, string>()); // "@Tuna" -> "<@id>", for the people picked from the list
  const pendingCaret = useRef<number | null>(null);
  const [files, setFiles] = useState<Picked[]>([]);
  const [notice, setNotice] = useState<string | null>(null);
  const selfId = useSession((s) => s.user?.id);
  const box = useRef<HTMLTextAreaElement>(null);
  const picker = useRef<HTMLInputElement>(null);

  // On leaving this channel, give back uploads that were never sent, so they don't pile up on the server
  // (it allows only a few unsent uploads at a time).
  const filesRef = useRef(files);
  filesRef.current = files;
  useEffect(
    () => () => {
      for (const f of filesRef.current) if (f.attachment) void chatApi.discardAttachment(channelId, f.attachment.id).catch(() => {});
    },
    [channelId],
  );

  // the @ autocomplete: is the caret inside an @word, and who matches it?
  const mention = canSend && mentionables.length > 0 ? findMentionQuery(text, caret) : null;
  const results = mention ? filterMentionables(mentionables, mention.query) : [];
  const listOpen = mention !== null && results.length > 0 && mention.start !== dismissedAt;
  const activeIdx = Math.min(active, Math.max(0, results.length - 1));

  // after picking someone we rewrite the text, then put the caret just after the inserted name
  useLayoutEffect(() => {
    if (pendingCaret.current !== null) {
      box.current?.setSelectionRange(pendingCaret.current, pendingCaret.current);
      pendingCaret.current = null;
    }
  }, [text]);

  function pick(m: Mentionable) {
    if (!mention) return;
    const label = `@${m.label}`;
    const before = text.slice(0, mention.start);
    const after = text.slice(caret);
    mentionMap.current.set(label, mentionToken(m));
    const pos = before.length + label.length + 1;
    pendingCaret.current = pos;
    setText(before + label + " " + after);
    setCaret(pos);
    setActive(0);
  }

  const uploading = files.some((f) => f.status === "uploading");
  const update = (key: string, patch: Partial<Picked>) => setFiles((fs) => fs.map((f) => (f.key === key ? { ...f, ...patch } : f)));

  function addFiles(list: File[]) {
    if (!canSend || !canAttach || list.length === 0) return;
    setNotice(null);
    const room = MAX_FILES - files.length;
    if (list.length > room) setNotice(`You can attach up to ${MAX_FILES} files to one message.`);
    for (const file of list.slice(0, Math.max(0, room))) {
      const key = crypto.randomUUID();
      if (file.size > MAX_BYTES) {
        setFiles((fs) => [...fs, { key, name: file.name, size: file.size, status: "error", error: "too large (max 25 MB)" }]);
        continue;
      }
      setFiles((fs) => [...fs, { key, name: file.name, size: file.size, status: "uploading" }]);
      chatApi.uploadAttachment(channelId, file).then(
        (attachment) => update(key, { status: "done", attachment }),
        (e) => update(key, { status: "error", error: e instanceof Error ? e.message : "upload failed" }),
      );
    }
  }

  function remove(f: Picked) {
    setFiles((fs) => fs.filter((x) => x.key !== f.key));
    if (f.attachment) void chatApi.discardAttachment(channelId, f.attachment.id).catch(() => {});
  }

  function send() {
    const content = applyMentions(text.trim(), mentionMap.current);
    const attachments = files.flatMap((f) => (f.attachment ? [f.attachment] : []));
    if ((!content && attachments.length === 0) || !selfId || !canSend || uploading) return;
    // The nonce is our own id for this message. The server echoes it back, which is how the pending
    // copy on screen gets swapped for the real one without a flicker or a duplicate.
    void useMessages.getState().send(channelId, content, crypto.randomUUID(), selfId, attachments);
    setText("");
    setCaret(0);
    mentionMap.current = new Map();
    setFiles([]);
    setNotice(null);
    box.current?.focus();
  }

  return (
    <div
      data-part="composer"
      className="px-4 pb-4"
      onDragOver={(e) => {
        if (canSend && canAttach && e.dataTransfer.types.includes("Files")) e.preventDefault(); // allow dropping
      }}
      onDrop={(e) => {
        if (!e.dataTransfer.files.length) return;
        e.preventDefault();
        addFiles([...e.dataTransfer.files]);
      }}
    >
      {notice && <p role="alert" className="mb-1 text-xs text-destructive">{notice}</p>}
      {files.length > 0 && (
        <ul data-part="composer-files" className="mb-2 flex flex-wrap gap-2">
          {files.map((f) => (
            <li key={f.key} data-status={f.status} className="flex items-center gap-2 rounded-md border bg-card px-2 py-1 text-xs">
              <FileText className="h-4 w-4 shrink-0 text-muted-foreground" />
              <span className="max-w-48 truncate">{f.name}</span>
              <span className={f.status === "error" ? "text-destructive" : "text-muted-foreground"}>
                {f.status === "uploading" ? "Uploading…" : f.status === "error" ? f.error : kb(f.size)}
              </span>
              <button type="button" aria-label={`Remove ${f.name}`} onClick={() => remove(f)} className="text-muted-foreground hover:text-foreground">
                <X className="h-3.5 w-3.5" />
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="relative">
      {listOpen && (
        <ul role="listbox" aria-label="Mention suggestions" data-part="mention-list" className="absolute right-0 bottom-full left-0 z-20 mb-1 max-h-64 overflow-y-auto rounded-lg border bg-card p-1 shadow-lg">
          {results.map((m, i) => (
            <li
              key={m.kind + m.id}
              role="option"
              aria-selected={i === activeIdx}
              // mouse down, not click: a click would first take focus away from the text box
              onMouseDown={(e) => { e.preventDefault(); pick(m); }}
              onMouseEnter={() => setActive(i)}
              className={"flex cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-sm " + (i === activeIdx ? "bg-muted" : "")}
            >
              {m.kind === "user" ? <Avatar name={m.label} avatarKey={m.avatarKey} id={m.id} size={20} /> : <span className="w-5 text-center text-muted-foreground">@</span>}
              <span className="font-medium">{m.label}</span>
              {m.sublabel && <span className="truncate text-xs text-muted-foreground">{m.sublabel}</span>}
            </li>
          ))}
        </ul>
      )}
      <div className="flex items-end rounded-lg border border-input bg-muted/50 focus-within:ring-2 focus-within:ring-ring">
        {canAttach && (
          <>
            <button
              type="button"
              aria-label="Attach files"
              title="Attach files"
              disabled={!canSend}
              onClick={() => picker.current?.click()}
              className="p-2.5 text-muted-foreground hover:text-foreground disabled:opacity-50"
            >
              <Paperclip className="h-5 w-5" />
            </button>
            <input
              ref={picker}
              type="file"
              multiple
              hidden
              aria-label="Choose files"
              onChange={(e) => {
                addFiles([...(e.target.files ?? [])]);
                e.target.value = ""; // so picking the same file again still fires
              }}
            />
          </>
        )}
        <textarea
          ref={box}
          data-part="composer-input"
          rows={1}
          value={text}
          disabled={!canSend}
          maxLength={7777}
          placeholder={canSend ? target : (disabledReason ?? "You don't have permission to send messages here.")}
          aria-label={target}
          onChange={(e) => { setText(e.target.value); setCaret(e.target.selectionStart); setActive(0); }}
          onSelect={(e) => setCaret(e.currentTarget.selectionStart)}
          onPaste={(e) => {
            const pasted = [...e.clipboardData.files];
            if (pasted.length) {
              e.preventDefault();
              addFiles(pasted);
            }
          }}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return;
            if (listOpen) {
              if (e.key === "ArrowDown") { e.preventDefault(); setActive((activeIdx + 1) % results.length); return; }
              if (e.key === "ArrowUp") { e.preventDefault(); setActive((activeIdx - 1 + results.length) % results.length); return; }
              if (e.key === "Enter" || e.key === "Tab") { e.preventDefault(); pick(results[activeIdx]); return; }
              if (e.key === "Escape") { e.preventDefault(); setDismissedAt(mention!.start); return; }
            }
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              send();
            }
          }}
          className={"max-h-40 min-h-11 flex-1 resize-none bg-transparent py-2.5 pr-3 text-sm focus-visible:outline-none disabled:opacity-60 " + (canAttach ? "pl-0" : "pl-3")}
        />
      </div>
      </div>
    </div>
  );
}
