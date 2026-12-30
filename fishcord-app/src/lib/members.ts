import type { MemberDto, RoleDto } from "@/api/types";

/** Server nickname, else global display name, else username. */
export const displayName = (m: Pick<MemberDto, "nickname" | "display_name" | "username">) =>
  m.nickname ?? m.display_name ?? m.username;

/** A member's name color: the color of their highest role that has one (like Discord). */
export function memberColor(member: Pick<MemberDto, "role_ids">, roles: RoleDto[]): string | undefined {
  const colored = roles
    .filter((r) => r.color && member.role_ids.includes(r.id))
    .sort((a, b) => b.position - a.position)[0];
  return colored?.color ? `#${colored.color.toString(16).padStart(6, "0")}` : undefined;
}
