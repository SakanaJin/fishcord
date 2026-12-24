// A tiny module that holds "who am I right now" so the API client can read the token
// without importing the session store (which imports the API client: that would be a cycle).
let token: string | null = null;
let onUnauthorized: (() => void) | null = null;

export const authState = {
  getToken: () => token,
  setToken: (t: string | null) => {
    token = t;
  },
  setUnauthorizedHandler: (fn: (() => void) | null) => {
    onUnauthorized = fn;
  },
  notifyUnauthorized: () => onUnauthorized?.(),
};
