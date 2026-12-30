import { useRef, useState } from "react";
import { useMessages } from "@/stores/messages";
import { useSession } from "@/stores/session";

/** The input bar. Enter sends, Shift+Enter makes a new line. */
export function Composer({ channelId, channelName, canSend }: { channelId: string; channelName: string; canSend: boolean }) {
  const [text, setText] = useState("");
  const selfId = useSession((s) => s.user?.id);
  const box = useRef<HTMLTextAreaElement>(null);

  function send() {
    const content = text.trim();
    if (!content || !selfId || !canSend) return;
    // The nonce is our own id for this message. The server echoes it back, which is how the pending
    // copy on screen gets swapped for the real one without a flicker or a duplicate.
    void useMessages.getState().send(channelId, content, crypto.randomUUID(), selfId);
    setText("");
    box.current?.focus();
  }

  return (
    <div data-part="composer" className="px-4 pb-4">
      <textarea
        ref={box}
        data-part="composer-input"
        rows={1}
        value={text}
        disabled={!canSend}
        maxLength={7777}
        placeholder={canSend ? `Message #${channelName}` : "You don't have permission to send messages here."}
        aria-label={`Message #${channelName}`}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            send();
          }
        }}
        className="max-h-40 min-h-11 w-full resize-none rounded-lg border border-input bg-muted/50 px-3 py-2.5 text-sm focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-60"
      />
    </div>
  );
}
