import { api } from "./instance";
import type { InviteDto, MemberDto, MessageDto, MessagePage, ServerDetailDto, ServerSummary } from "./types";

export const chatApi = {
  getServer: (id: string) => api.get<ServerDetailDto>(`/servers/${id}`),
  getMembers: (id: string) => api.get<MemberDto[]>(`/servers/${id}/members`),
  createServer: (name: string) => api.post<ServerDetailDto>("/servers", { name }),
  createInvite: (serverId: string) => api.post<InviteDto>(`/servers/${serverId}/invites`, {}),
  redeemInvite: (code: string) => api.post<ServerSummary>(`/invites/${encodeURIComponent(code.trim())}`),

  /** newest first; pass the oldest id you already have as `before` to page backwards */
  getMessages: (channelId: string, before?: string, limit = 50) => {
    const qs = new URLSearchParams({ limit: String(limit) });
    if (before) qs.set("before", before);
    return api.get<MessagePage>(`/channels/${channelId}/messages?${qs}`);
  },
  sendMessage: (channelId: string, body: { snowflake_id: string; content: string; reply_to_id?: string; attachment_ids?: string[] }) =>
    api.post<MessageDto>(`/channels/${channelId}/messages`, body),
  ack: (channelId: string, messageId: string) => api.post<null>(`/channels/${channelId}/messages/${messageId}/ack`),
};
