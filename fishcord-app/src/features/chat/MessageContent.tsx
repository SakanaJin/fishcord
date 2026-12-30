import { useMemo } from "react";
import type { MemberDto, RoleDto } from "@/api/types";
import { tokenize } from "@/lib/content";
import { displayName } from "@/lib/members";
import { openExternal } from "@/lib/open-external";

export interface Lookups {
  members: Map<string, MemberDto>;
  roles: Map<string, RoleDto>;
}

/** Message text with mentions shown as names and links made clickable. (Markdown comes later.) */
export function MessageContent({ content, lookups, selfId }: { content: string; lookups: Lookups; selfId: string | null }) {
  const pieces = useMemo(() => tokenize(content), [content]);
  return (
    <div data-part="message-content" className="break-words whitespace-pre-wrap">
      {pieces.map((p, i) => {
        switch (p.type) {
          case "text":
            return <span key={i}>{p.value}</span>;
          case "user": {
            const m = lookups.members.get(p.id);
            return (
              <span key={i} data-part="mention" data-self={p.id === selfId} className="rounded bg-primary/20 px-0.5 font-medium text-primary">
                @{m ? displayName(m) : "unknown-user"}
              </span>
            );
          }
          case "role": {
            const r = lookups.roles.get(p.id);
            return <span key={i} data-part="mention" className="rounded bg-primary/20 px-0.5 font-medium text-primary">@{r?.name ?? "deleted-role"}</span>;
          }
          case "everyone":
            return <span key={i} data-part="mention" className="rounded bg-primary/20 px-0.5 font-medium text-primary">@everyone</span>;
          case "link":
            return (
              <a key={i} href={p.url} data-part="link" className="text-primary underline-offset-2 hover:underline"
                onClick={(e) => { e.preventDefault(); void openExternal(p.url); }}>
                {p.url}
              </a>
            );
        }
      })}
    </div>
  );
}
