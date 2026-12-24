import { useState } from "react";
import { useGateway } from "@/gateway/store";
import { Button } from "@/components/ui/button";
import { useSession } from "@/stores/session";
import { ConnectionBadge } from "./ConnectionBadge";
import { SettingsPanel } from "./SettingsPanel";

/**
 * Placeholder for the real app. The layout (sidebar + main + status bar) and the data-part
 * names are the ones real features will keep; only the contents change.
 */
export function AppShell() {
  const user = useSession((s) => s.user);
  const ready = useGateway((s) => s.ready);
  const [view, setView] = useState<"home" | "settings">("home");

  return (
    <div data-part="app-shell" className="grid h-full grid-cols-[16rem_1fr] grid-rows-[1fr_auto]">
      <aside data-part="sidebar" className="row-span-1 flex flex-col gap-2 border-r bg-card p-3">
        <h2 className="px-2 text-xs font-semibold uppercase tracking-wide text-muted-foreground">Servers</h2>
        <nav data-part="server-list" className="grid gap-1">
          {ready?.servers.length === 0 && <p className="px-2 text-sm text-muted-foreground">You aren't in any servers yet.</p>}
          {ready?.servers.map((s) => (
            <button key={s.id} data-part="server-item" className="rounded-md px-2 py-1.5 text-left text-sm hover:bg-muted">
              {s.name}
            </button>
          ))}
        </nav>
        <div className="mt-auto flex gap-2">
          <Button variant={view === "home" ? "secondary" : "ghost"} size="sm" onClick={() => setView("home")}>Home</Button>
          <Button variant={view === "settings" ? "secondary" : "ghost"} size="sm" onClick={() => setView("settings")}>Settings</Button>
        </div>
      </aside>

      <main data-part="main" className="overflow-auto p-6">
        {view === "settings" ? (
          <SettingsPanel />
        ) : (
          <div className="grid gap-2">
            <h1 className="text-xl font-semibold">Welcome, {user?.display_name ?? user?.username}</h1>
            <p className="text-sm text-muted-foreground">
              Signed in, and the live connection is {ready ? "up" : "starting"}. Servers, channels and messages are next.
            </p>
            {ready && (
              <p className="text-sm text-muted-foreground">
                {ready.servers.length} server(s), {ready.dm_channels.length} DM(s),{" "}
                {Object.keys(useGateway.getState().presences).length} friend(s) or server-mates online.
              </p>
            )}
          </div>
        )}
      </main>

      <footer data-part="status-bar" className="col-span-2 flex items-center justify-between border-t px-3 py-1.5">
        <span className="text-xs text-muted-foreground">{user?.username}</span>
        <ConnectionBadge />
      </footer>
    </div>
  );
}
