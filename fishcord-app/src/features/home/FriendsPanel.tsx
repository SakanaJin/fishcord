import { Ban, Check, MessageSquare, UserMinus, X } from "lucide-react";
import { useState, type ReactNode } from "react";
import type { RelationshipDto, UserDto } from "@/api/types";
import { AvatarWithStatus, statusText } from "@/components/AvatarWithStatus";
import { Field, FormMessage } from "@/components/field";
import { Button } from "@/components/ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useGateway } from "@/gateway/store";
import { useSubmit } from "@/lib/use-submit";
import { openDirectMessage } from "@/stores/dms";
import { ofKind, useRelationships } from "@/stores/relationships";

const iconButton = "rounded-full bg-muted p-2 text-muted-foreground hover:text-foreground";
const nameOf = (u: UserDto) => u.display_name ?? u.username;
const byName = (a: RelationshipDto, b: RelationshipDto) => nameOf(a.user).localeCompare(nameOf(b.user));

function Row({ user, status, note, children }: { user: UserDto; status?: string; note?: string; children: ReactNode }) {
  const name = nameOf(user);
  return (
    <li data-part="friend-row" className="flex items-center gap-3 rounded-md px-2 py-2 hover:bg-muted/50">
      <AvatarWithStatus name={name} avatarKey={user.avatar_key} id={user.id} size={36} status={status} />
      <div className="min-w-0 flex-1">
        <div className="truncate font-medium">{name} <span className="text-xs font-normal text-muted-foreground">@{user.username}</span></div>
        <div className="text-xs text-muted-foreground">{note ?? (status ? statusText(status) : "")}</div>
      </div>
      <div className="flex gap-2">{children}</div>
    </li>
  );
}

function Empty({ children }: { children: ReactNode }) {
  return <p className="px-2 py-6 text-center text-sm text-muted-foreground">{children}</p>;
}

function AddFriend() {
  const [username, setUsername] = useState("");
  const [sent, setSent] = useState<string | null>(null);
  const { run, pending, formMessage } = useSubmit(async () => {
    const name = username.trim();
    setSent(null);
    const rel = await useRelationships.getState().sendRequest(name);
    setSent(rel.kind === "friend" ? `You and ${name} are now friends.` : `Friend request sent to ${name}.`);
    setUsername("");
  });
  return (
    <form className="grid max-w-sm gap-3 py-2" onSubmit={(e) => { e.preventDefault(); void run(); }}>
      <p className="text-sm text-muted-foreground">You can add a friend with their username.</p>
      <FormMessage>{formMessage([])}</FormMessage>
      <Field name="friend-username" label="Username" value={username} onChange={(e) => { setUsername(e.target.value); setSent(null); }} autoComplete="off" />
      <Button type="submit" disabled={pending || !username.trim()}>{pending ? "Sending…" : "Send friend request"}</Button>
      {sent && <p role="status" className="text-sm text-success">{sent}</p>}
    </form>
  );
}

/** The Home screen: your friends, who wants to be one, who you blocked, and a way to add someone. */
export function FriendsPanel() {
  const items = useRelationships((s) => s.items);
  const presences = useGateway((s) => s.presences);
  const [notice, setNotice] = useState<string | null>(null);

  /** run an action; if the server refuses, say why */
  const act = (p: Promise<unknown>) => {
    setNotice(null);
    p.catch((e) => setNotice(e instanceof Error ? e.message : "Something went wrong."));
  };
  const store = useRelationships.getState;

  const friends = ofKind(items, "friend").sort(byName);
  const online = friends.filter((r) => presences[r.user.id]);
  const incoming = ofKind(items, "pending_in").sort(byName);
  const outgoing = ofKind(items, "pending_out").sort(byName);
  const blocked = ofKind(items, "blocked").sort(byName);

  const friendRow = (r: RelationshipDto) => {
    const name = nameOf(r.user);
    return (
      <Row key={r.user.id} user={r.user} status={presences[r.user.id] ?? "offline"}>
        <button aria-label={`Message ${name}`} title="Message" className={iconButton} onClick={() => act(openDirectMessage(r.user.id))}><MessageSquare className="h-4 w-4" /></button>
        <button aria-label={`Remove ${name}`} title="Remove friend" className={iconButton} onClick={() => act(store().remove(r.user.id))}><UserMinus className="h-4 w-4" /></button>
        <button aria-label={`Block ${name}`} title="Block" className={iconButton + " hover:text-destructive"} onClick={() => act(store().block(r.user.id))}><Ban className="h-4 w-4" /></button>
      </Row>
    );
  };

  return (
    <main data-part="main" className="flex min-h-0 min-w-0 flex-col">
      <header data-part="channel-header" className="flex h-12 items-center border-b px-4">
        <h1 className="font-semibold">Friends</h1>
      </header>
      <div data-part="friends-panel" className="min-h-0 flex-1 overflow-y-auto p-4">
        {notice && <p role="alert" className="mb-3 rounded-md border border-destructive/40 bg-destructive/10 px-3 py-1.5 text-sm text-destructive">{notice}</p>}
        <Tabs defaultValue="all">
          <TabsList>
            <TabsTrigger value="online">Online</TabsTrigger>
            <TabsTrigger value="all">All</TabsTrigger>
            <TabsTrigger value="pending">
              Pending{incoming.length > 0 && <span aria-label={`${incoming.length} incoming`} className="ml-1.5 rounded-full bg-destructive px-1.5 text-xs font-bold text-destructive-foreground">{incoming.length}</span>}
            </TabsTrigger>
            <TabsTrigger value="blocked">Blocked</TabsTrigger>
            <TabsTrigger value="add">Add friend</TabsTrigger>
          </TabsList>

          <TabsContent value="online">
            <ul>{online.map(friendRow)}</ul>
            {online.length === 0 && <Empty>No friends are online right now.</Empty>}
          </TabsContent>

          <TabsContent value="all">
            <ul>{friends.map(friendRow)}</ul>
            {friends.length === 0 && <Empty>No friends yet. Add someone by username, or click a name in a server.</Empty>}
          </TabsContent>

          <TabsContent value="pending">
            <ul>
              {incoming.map((r) => {
                const name = nameOf(r.user);
                return (
                  <Row key={r.user.id} user={r.user} note="Incoming friend request">
                    <button aria-label={`Accept ${name}`} title="Accept" className={iconButton + " hover:text-success"} onClick={() => act(store().accept(r.user.id))}><Check className="h-4 w-4" /></button>
                    <button aria-label={`Decline ${name}`} title="Decline" className={iconButton + " hover:text-destructive"} onClick={() => act(store().remove(r.user.id))}><X className="h-4 w-4" /></button>
                  </Row>
                );
              })}
              {outgoing.map((r) => (
                <Row key={r.user.id} user={r.user} note="Outgoing friend request">
                  <button aria-label={`Cancel request to ${nameOf(r.user)}`} title="Cancel" className={iconButton + " hover:text-destructive"} onClick={() => act(store().remove(r.user.id))}><X className="h-4 w-4" /></button>
                </Row>
              ))}
            </ul>
            {incoming.length + outgoing.length === 0 && <Empty>No pending friend requests.</Empty>}
          </TabsContent>

          <TabsContent value="blocked">
            <ul>
              {blocked.map((r) => (
                <Row key={r.user.id} user={r.user} note="Blocked">
                  <Button size="sm" variant="secondary" aria-label={`Unblock ${nameOf(r.user)}`} onClick={() => act(store().remove(r.user.id))}>Unblock</Button>
                </Row>
              ))}
            </ul>
            {blocked.length === 0 && <Empty>You haven't blocked anyone.</Empty>}
          </TabsContent>

          <TabsContent value="add"><AddFriend /></TabsContent>
        </Tabs>
      </div>
    </main>
  );
}
