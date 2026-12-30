import { mediaUrl } from "@/lib/endpoints";
import { cn } from "@/lib/utils";
import { useSettings } from "@/stores/settings";

/** A picture if they have one, otherwise a colored circle with their first letter. */
export function Avatar({ name, avatarKey, id, size = 40, className }: {
  name: string;
  avatarKey?: string | null;
  /** used only to pick a stable fallback color */
  id?: string;
  size?: number;
  className?: string;
}) {
  const apiBase = useSettings((s) => s.apiBase);
  const style = { width: size, height: size, fontSize: size * 0.42 };
  if (avatarKey) {
    return <img data-part="avatar" src={mediaUrl(apiBase, avatarKey)} alt="" style={style} className={cn("shrink-0 rounded-full object-cover", className)} />;
  }
  let hue = 0;
  for (const ch of id ?? name) hue = (hue * 31 + ch.charCodeAt(0)) % 360;
  return (
    <span
      data-part="avatar"
      aria-hidden
      style={{ ...style, background: `hsl(${hue} 45% 40%)` }}
      className={cn("inline-flex shrink-0 items-center justify-center rounded-full font-semibold text-white select-none", className)}
    >
      {name.trim().charAt(0).toUpperCase() || "?"}
    </span>
  );
}
