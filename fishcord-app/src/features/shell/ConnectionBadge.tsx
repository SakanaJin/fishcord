import type { GatewayStatus } from "@/gateway/client";
import { useGateway } from "@/gateway/store";
import { cn } from "@/lib/utils";

const LABELS: Record<GatewayStatus, string> = {
  disconnected: "Offline",
  connecting: "Connecting…",
  identifying: "Signing in…",
  ready: "Connected",
  reconnecting: "Reconnecting…",
};

export function ConnectionBadge() {
  const status = useGateway((s) => s.status);
  return (
    <span data-part="connection-badge" data-status={status} className="inline-flex items-center gap-2 text-xs text-muted-foreground">
      <span
        className={cn(
          "h-2 w-2 rounded-full",
          status === "ready" ? "bg-success" : status === "disconnected" ? "bg-destructive" : "animate-pulse bg-muted-foreground",
        )}
      />
      {LABELS[status]}
    </span>
  );
}
