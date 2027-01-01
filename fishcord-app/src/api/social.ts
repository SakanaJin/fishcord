import { api } from "./instance";
import type { DmChannelDto, RelationshipDto } from "./types";

/** Friends, blocking and direct messages. */
export const socialApi = {
  relationships: () => api.get<RelationshipDto[]>("/relationships"),
  /** ask someone to be friends by username (if they already asked you, this accepts) */
  sendRequest: (username: string) => api.post<RelationshipDto>("/relationships", { username }),
  accept: (userId: string) => api.put<null>(`/relationships/${userId}`),
  /** one endpoint for: cancel a request, decline a request, unfriend, unblock */
  remove: (userId: string) => api.del<null>(`/relationships/${userId}`),
  block: (userId: string) => api.put<RelationshipDto>(`/relationships/${userId}/block`),

  dms: () => api.get<DmChannelDto[]>("/dms"),
  /** opens the conversation, or returns the one that already exists */
  openDm: (userId: string) => api.post<DmChannelDto>("/dms", { user_id: userId }),
};
