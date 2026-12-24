import { useSettings } from "@/stores/settings";
import { authState } from "./auth-state";
import { createApiClient } from "./client";

/** The one API client the app uses. */
export const api = createApiClient({
  getBase: () => useSettings.getState().apiBase,
  getToken: authState.getToken,
  onUnauthorized: authState.notifyUnauthorized,
});
