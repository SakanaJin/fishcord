import { sendGateway } from "@/gateway/store";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { useSession } from "@/stores/session";
import { useSettings, type ColorMode } from "@/stores/settings";
import { useThemeFiles } from "@/themes/use-themes";
import type { Status } from "@/api/types";

const selectClass =
  "h-9 rounded-md border border-input bg-transparent px-2 text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring";

export function SettingsPanel() {
  const { colorMode, enabledThemes, presence, apiBase, update } = useSettings();
  const { supported, available, refresh, openFolder } = useThemeFiles();
  const logout = useSession((s) => s.logout);

  const toggleTheme = (id: string, on: boolean) =>
    update({ enabledThemes: on ? [...enabledThemes, id] : enabledThemes.filter((t) => t !== id) });

  return (
    <section data-part="settings-panel" className="grid max-w-md gap-6">
      <div className="grid gap-1.5">
        <Label htmlFor="color-mode">Appearance</Label>
        <select id="color-mode" className={selectClass} value={colorMode}
          onChange={(e) => void update({ colorMode: e.target.value as ColorMode })}>
          <option value="system">Match system</option>
          <option value="light">Light</option>
          <option value="dark">Dark</option>
        </select>
      </div>

      <div className="grid gap-1.5">
        <Label htmlFor="presence">Status</Label>
        <select id="presence" className={selectClass} value={presence}
          onChange={(e) => {
            const status = e.target.value as Status;
            void update({ presence: status });
            sendGateway({ op: "set_status", status });
          }}>
          <option value="online">Online</option>
          <option value="idle">Idle</option>
          <option value="dnd">Do not disturb</option>
          <option value="invisible">Invisible</option>
        </select>
      </div>

      <div data-part="theme-list" className="grid gap-2">
        <Label>Custom themes</Label>
        {!supported ? (
          <p className="text-sm text-muted-foreground">Custom themes need the desktop app.</p>
        ) : (
          <>
            {available.length === 0 && (
              <p className="text-sm text-muted-foreground">No themes yet. Drop a .css file in the themes folder.</p>
            )}
            {available.map((t) => (
              <label key={t.id} className="flex items-start gap-2 text-sm">
                <input type="checkbox" className="mt-1" checked={enabledThemes.includes(t.id)}
                  onChange={(e) => void toggleTheme(t.id, e.target.checked)} />
                <span>
                  {t.name}
                  {t.author && <span className="text-muted-foreground"> by {t.author}</span>}
                  {t.description && <span className="block text-xs text-muted-foreground">{t.description}</span>}
                </span>
              </label>
            ))}
            <div className="flex gap-2">
              <Button variant="secondary" size="sm" onClick={() => void openFolder()}>Open themes folder</Button>
              <Button variant="ghost" size="sm" onClick={() => void refresh()}>Reload</Button>
            </div>
          </>
        )}
      </div>

      <div className="grid gap-1 text-sm">
        <span className="text-muted-foreground">Server: {apiBase}</span>
        <div>
          <Button variant="outline" onClick={() => void logout()}>Log out</Button>
        </div>
      </div>
    </section>
  );
}
