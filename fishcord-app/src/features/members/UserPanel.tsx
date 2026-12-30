import { Settings } from "lucide-react";
import { Avatar } from "@/components/Avatar";
import { Dialog, DialogContent, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { ConnectionBadge } from "@/features/shell/ConnectionBadge";
import { SettingsPanel } from "@/features/shell/SettingsPanel";
import { useSession } from "@/stores/session";

/** You, at the bottom-left: avatar, name, connection state, and the settings button. */
export function UserPanel() {
  const user = useSession((s) => s.user);
  if (!user) return null;
  const name = user.display_name ?? user.username;
  return (
    <div data-part="user-panel" className="flex items-center gap-2 border-t bg-muted/40 p-2">
      <Avatar name={name} avatarKey={user.avatar_key} id={user.id} size={32} />
      <div className="min-w-0 flex-1">
        <div className="truncate text-sm font-medium">{name}</div>
        <ConnectionBadge />
      </div>
      <Dialog>
        <DialogTrigger asChild>
          <button aria-label="Settings" title="Settings" className="rounded-md p-1.5 text-muted-foreground hover:bg-muted hover:text-foreground">
            <Settings className="h-4 w-4" />
          </button>
        </DialogTrigger>
        <DialogContent className="max-w-lg">
          <DialogTitle>Settings</DialogTitle>
          <SettingsPanel />
        </DialogContent>
      </Dialog>
    </div>
  );
}
