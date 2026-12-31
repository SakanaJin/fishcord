import type { ReactNode } from "react";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";

/** A small fixed set for quick reactions. (A searchable picker and the server's custom emoji come later.) */
export const QUICK_EMOJI = [
  "👍", "👎", "❤️", "😂", "😮", "😢", "😡", "🎉",
  "🔥", "👀", "✅", "❌", "💯", "🙏", "👏", "🤔",
  "😍", "😎", "🥲", "😭", "🤣", "🫡", "💀", "✨",
  "🐟", "🍣", "🐠", "🦈", "🌊", "👋", "🤝", "🫠",
];

/** Wrap any button in <EmojiPicker> and it opens a grid of emoji under it. */
export function EmojiPicker({ open, onOpenChange, onPick, children }: {
  open: boolean;
  onOpenChange(open: boolean): void;
  onPick(emoji: string): void;
  children: ReactNode;
}) {
  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      <PopoverTrigger asChild>{children}</PopoverTrigger>
      <PopoverContent data-part="emoji-picker" align="end" className="grid w-72 grid-cols-8 gap-1 p-2">
        {QUICK_EMOJI.map((e) => (
          <button
            key={e}
            type="button"
            aria-label={`React with ${e}`}
            onClick={() => {
              onPick(e);
              onOpenChange(false);
            }}
            className="rounded-md p-1 text-lg hover:bg-muted"
          >
            {e}
          </button>
        ))}
      </PopoverContent>
    </Popover>
  );
}
