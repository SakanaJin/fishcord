import { Avatar } from "@/components/Avatar";

const DOT: Record<string, string> = { online: "bg-success", idle: "bg-yellow-500", dnd: "bg-destructive" };
export const statusText = (s: string) => (s === "dnd" ? "Do not disturb" : s.charAt(0).toUpperCase() + s.slice(1));

/** An avatar with the little presence dot in the corner (no dot when offline). */
export function AvatarWithStatus({ name, avatarKey, id, size = 32, status }: {
  name: string;
  avatarKey?: string | null;
  id?: string;
  size?: number;
  status?: string;
}) {
  return (
    <span className="relative inline-flex shrink-0">
      <Avatar name={name} avatarKey={avatarKey} id={id} size={size} />
      {status && status !== "offline" && (
        <span aria-label={status} className={`absolute -right-0.5 -bottom-0.5 h-3 w-3 rounded-full border-2 border-card ${DOT[status] ?? "bg-success"}`} />
      )}
    </span>
  );
}
