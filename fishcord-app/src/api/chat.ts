import { api } from "./instance";
import type { AttachmentDto, InviteDto, MemberDto, MessageDto, MessagePage, ServerDetailDto, ServerSummary } from "./types";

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
  editMessage: (channelId: string, messageId: string, content: string) =>
    api.put<MessageDto>(`/channels/${channelId}/messages/${messageId}`, { content }),
  deleteMessage: (channelId: string, messageId: string) => api.del<null>(`/channels/${channelId}/messages/${messageId}`),

  // the emoji goes in the url, so it has to be percent-encoded
  addReaction: (channelId: string, messageId: string, emoji: string) =>
    api.put<null>(`/channels/${channelId}/messages/${messageId}/reactions/${encodeURIComponent(emoji)}`),
  removeReaction: (channelId: string, messageId: string, emoji: string) =>
    api.del<null>(`/channels/${channelId}/messages/${messageId}/reactions/${encodeURIComponent(emoji)}`),

  /** step 1 of sending a file: upload it, then pass the returned id as `attachment_ids` when sending the message */
  uploadAttachment: (channelId: string, file: File) => {
    const form = new FormData();
    form.append("file", file, file.name);
    return api.upload<AttachmentDto>(`/channels/${channelId}/attachments`, form);
  },
  discardAttachment: (channelId: string, attachmentId: string) =>
    api.del<null>(`/channels/${channelId}/attachments/${attachmentId}`),
  ack: (channelId: string, messageId: string) => api.post<null>(`/channels/${channelId}/messages/${messageId}/ack`),
};
