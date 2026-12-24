import { api } from "./instance";
import type { LoginResponse, RegisterBody, UserDto } from "./types";

export const authApi = {
  login: (email: string, password: string) => api.post<LoginResponse>("/auth/login", { email, password }),
  register: (body: RegisterBody) => api.post<LoginResponse>("/auth", body),
  me: () => api.get<UserDto>("/auth/me"),
  logout: () => api.post<null>("/auth/logout"),
};
