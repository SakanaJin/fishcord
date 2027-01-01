import { useState, type ReactNode } from "react";
import { AvatarWithStatus, statusText } from "@/components/AvatarWithStatus";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { useGateway } from "@/gateway/store";
import { openDirectMessage } from "@/stores/dms";
import { useRelationships } from "@/stores/relationships";
import { useSession } from "@/stores/session";

interface Person {
  id: string;
  username: string;
  display_name: string | null;
  avatar_key: string | null;
  is_bot: boolean;
}

/** Click someone's name and get a small card: who they are, send a message, add as a friend. */
export function UserCard({ user, children }: { user: Person; children: ReactNode }) {
  const selfId = useSession((s) => s.user?.id);
  const kind = useRelationships((s) => s.items.find((r) => r.user.id === user.id)?.kind);
  const status = useGateway((s) => s.presences[user.id] ?? "offline");
  const [open, setOpen] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const name = user.display_name ?? user.username;

  async function run(action: () => Promise<unknown>, closeAfter = false) {
    setBusy(true);
    setError(null);
    try {
      await action();
      if (closeAfter) setOpen(false);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Something went wrong.");
    } finally {
      setBusy(false);
    }
  }

  const rel = useRelationships.getState;
  return (
    <Popover open={open} onOpenChange={(o) => { setOpen(o); if (o) setError(null); }}>
      <PopoverTrigger asChild>{children}</PopoverTrigger>
      <PopoverContent data-part="user-card" side="left" align="start" className="w-64 p-3">
        <div className="flex items-center gap-3">
          <AvatarWithStatus name={name} avatarKey={user.avatar_key} id={user.id} size={48} status={status} />
          <div className="min-w-0">
            <div className="truncate font-semibold">{name}</div>
            <div className="truncate text-xs text-muted-foreground">@{user.username}</div>
            <div className="text-xs text-muted-foreground">{statusText(status)}</div>
          </div>
        </div>
        {user.id !== selfId && (
          <div className="mt-3 grid gap-2">
            <Button size="sm" disabled={busy} onClick={() => void run(() => openDirectMessage(user.id), true)}>Send message</Button>
            {!user.is_bot && !kind && (
              <Button size="sm" variant="secondary" disabled={busy} onClick={() => void run(() => rel().sendRequest(user.username))}>Add friend</Button>
            )}
            {kind === "pending_in" && (
              <Button size="sm" variant="secondary" disabled={busy} onClick={() => void run(() => rel().accept(user.id))}>Accept friend request</Button>
            )}
            {kind === "friend" && <p className="text-center text-xs text-muted-foreground">Friends</p>}
            {kind === "pending_out" && <p className="text-center text-xs text-muted-foreground">Friend request sent</p>}
            {kind === "blocked" && <p className="text-center text-xs text-muted-foreground">Blocked</p>}
          </div>
        )}
        {error && <p role="alert" className="mt-2 text-xs text-destructive">{error}</p>}
      </PopoverContent>
    </Popover>
  );
}
