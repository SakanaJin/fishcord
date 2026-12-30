import { UserPlus } from "lucide-react";
import { useState } from "react";
import { chatApi } from "@/api/chat";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";

/** Makes a fresh invite code when opened. Send the code to a friend; they paste it under "Join". */
export function InviteDialog({ serverId }: { serverId: string }) {
  const [code, setCode] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  async function onOpenChange(open: boolean) {
    if (!open) return;
    setCode(null);
    setError(null);
    setCopied(false);
    try {
      setCode((await chatApi.createInvite(serverId)).code);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Couldn't create an invite.");
    }
  }

  return (
    <Dialog onOpenChange={(o) => void onOpenChange(o)}>
      <DialogTrigger asChild>
        <button aria-label="Invite people" title="Invite people" className="rounded-md p-1.5 text-muted-foreground hover:bg-muted hover:text-foreground">
          <UserPlus className="h-4 w-4" />
        </button>
      </DialogTrigger>
      <DialogContent>
        <DialogTitle>Invite people</DialogTitle>
        <DialogDescription>Send this code to a friend. It works for a week.</DialogDescription>
        {error && <p role="alert" className="text-sm text-destructive">{error}</p>}
        {!error && !code && <p className="text-sm text-muted-foreground">Making a code…</p>}
        {code && (
          <div className="flex gap-2">
            <Input readOnly value={code} aria-label="Invite code" onFocus={(e) => e.currentTarget.select()} />
            <Button
              variant="secondary"
              onClick={() => void navigator.clipboard.writeText(code).then(() => setCopied(true)).catch(() => {})}
            >
              {copied ? "Copied" : "Copy"}
            </Button>
          </div>
        )}
      </DialogContent>
    </Dialog>
  );
}
