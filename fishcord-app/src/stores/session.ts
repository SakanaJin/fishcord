import { create } from "zustand";
import { authState } from "@/api/auth-state";
import { authApi } from "@/api/auth";
import { ApiError } from "@/api/client";
import type { RegisterBody, UserDto } from "@/api/types";
import { startGateway, stopGateway } from "@/gateway/store";
import { getPlatform } from "@/platform";
import { resetChatState } from "./reset";
import { useSettings } from "./settings";

type SessionStatus = "booting" | "signedOut" | "signedIn" | "unreachable";

interface SessionState {
  status: SessionStatus;
  user: UserDto | null;
  boot(): Promise<void>;
  login(email: string, password: string): Promise<void>;
  register(body: RegisterBody): Promise<void>;
  logout(): Promise<void>;
}

/** One saved token per server address, so switching servers doesn't mix them up. */
const account = () => `session-token:${useSettings.getState().apiBase}`;

async function enter(token: string, user: UserDto, set: (s: Partial<SessionState>) => void) {
  authState.setToken(token);
  set({ status: "signedIn", user });
  startGateway(token, () => {
    // The socket closed before we got through identify. If the token is dead this 401s and the
    // API client signs us out; if the server is just down it fails quietly and the socket retries.
    authApi.me().catch(() => {});
  });
}

async function leave(set: (s: Partial<SessionState>) => void) {
  stopGateway();
  resetChatState();
  authState.setToken(null);
  const { secrets } = await getPlatform();
  await secrets.delete(account());
  set({ status: "signedOut", user: null });
}

let bootPromise: Promise<void> | null = null;

export const useSession = create<SessionState>()((set) => {
  // any request that comes back 401 while we hold a token means the session is gone
  authState.setUnauthorizedHandler(() => void leave(set));

  return {
    status: "booting",
    user: null,

    // React's StrictMode runs effects twice in dev; boot only once.
    boot() {
      bootPromise ??= (async () => {
        await useSettings.getState().load();
        const { secrets } = await getPlatform();
        const token = await secrets.get(account());
        if (!token) return set({ status: "signedOut" });
        authState.setToken(token);
        try {
          await enter(token, await authApi.me(), set);
        } catch (e) {
          authState.setToken(null);
          if (e instanceof ApiError && e.isNetwork) return set({ status: "unreachable" });
          await leave(set); // bad or expired token
        }
      })().finally(() => {
        bootPromise = null;
      });
      return bootPromise;
    },

    async login(email, password) {
      const { token, user } = await authApi.login(email.trim(), password);
      await (await getPlatform()).secrets.set(account(), token);
      await enter(token, user, set);
    },

    async register(body) {
      const { token, user } = await authApi.register(body);
      await (await getPlatform()).secrets.set(account(), token);
      await enter(token, user, set);
    },

    async logout() {
      try {
        await authApi.logout(); // revoke the session on the server (best effort)
      } catch {
        /* offline or already expired: we still sign out locally */
      }
      await leave(set);
    },
  };
});
