import { useState } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useSettings } from "@/stores/settings";

/** Which fishcord server to talk to. Tucked away because most people never change it. */
export function ServerField() {
  const apiBase = useSettings((s) => s.apiBase);
  const update = useSettings((s) => s.update);
  const [value, setValue] = useState(apiBase);
  const [message, setMessage] = useState<string | null>(null);

  async function save() {
    try {
      await update({ apiBase: value });
      setMessage("Saved.");
    } catch (e) {
      setMessage(e instanceof Error ? e.message : "Couldn't save.");
    }
  }

  return (
    <details data-part="server-field" className="text-sm">
      <summary className="cursor-pointer text-muted-foreground">Server: {apiBase}</summary>
      <div className="mt-3 grid gap-2">
        <Label htmlFor="server">Server address</Label>
        <div className="flex gap-2">
          <Input id="server" value={value} onChange={(e) => setValue(e.target.value)} placeholder="https://chat.example.com" />
          <Button type="button" variant="secondary" onClick={() => void save()}>
            Save
          </Button>
        </div>
        {message && <p className="text-xs text-muted-foreground">{message}</p>}
      </div>
    </details>
  );
}
