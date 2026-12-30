import { useState, type ReactNode } from "react";
import { chatApi } from "@/api/chat";
import { Field, FormMessage } from "@/components/field";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useSubmit } from "@/lib/use-submit";
import { useNav } from "@/stores/nav";
import { useServers } from "@/stores/servers";

/** The "+" on the rail: make a new server, or join one with an invite code a friend gave you. */
export function AddServerDialog({ trigger }: { trigger: ReactNode }) {
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const [code, setCode] = useState("");

  const create = useSubmit(async () => {
    const detail = await chatApi.createServer(name.trim());
    useServers.getState().addToList({ id: detail.id, name: detail.name, icon_key: detail.icon_key });
    setOpen(false);
    setName("");
    await useNav.getState().selectServer(detail.id);
  });

  const join = useSubmit(async () => {
    const server = await chatApi.redeemInvite(code);
    useServers.getState().addToList({ id: server.id, name: server.name, icon_key: server.icon_key });
    setOpen(false);
    setCode("");
    await useNav.getState().selectServer(server.id);
  });

  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>{trigger}</DialogTrigger>
      <DialogContent>
        <DialogTitle>Add a server</DialogTitle>
        <DialogDescription>Start your own, or join one with an invite code.</DialogDescription>
        <Tabs defaultValue="join">
          <TabsList>
            <TabsTrigger value="join">Join</TabsTrigger>
            <TabsTrigger value="create">Create</TabsTrigger>
          </TabsList>
          <TabsContent value="join">
            <form className="grid gap-4" onSubmit={(e) => { e.preventDefault(); void join.run(); }}>
              <FormMessage>{join.formMessage(["code"])}</FormMessage>
              <Field name="invite-code" label="Invite code" value={code} onChange={(e) => setCode(e.target.value)} required />
              <Button type="submit" disabled={join.pending || !code.trim()}>{join.pending ? "Joining…" : "Join server"}</Button>
            </form>
          </TabsContent>
          <TabsContent value="create">
            <form className="grid gap-4" onSubmit={(e) => { e.preventDefault(); void create.run(); }}>
              <FormMessage>{create.formMessage(["name"])}</FormMessage>
              <Field name="server-name" label="Server name" value={name} onChange={(e) => setName(e.target.value)} errors={create.fieldErrors("name")} required />
              <Button type="submit" disabled={create.pending || !name.trim()}>{create.pending ? "Creating…" : "Create server"}</Button>
            </form>
          </TabsContent>
        </Tabs>
      </DialogContent>
    </Dialog>
  );
}
