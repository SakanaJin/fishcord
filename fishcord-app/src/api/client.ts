import { apiUrl } from "@/lib/endpoints";

/** The backend wraps every response: { has_errors, errors, form_errors, data } */
interface Envelope<T> {
  has_errors: boolean;
  errors: string[];
  form_errors: Record<string, string[]>;
  data: T | null;
}

export class ApiError extends Error {
  constructor(
    public status: number,
    public errors: string[] = [],
    public formErrors: Record<string, string[]> = {},
  ) {
    super(errors[0] ?? Object.values(formErrors)[0]?.[0] ?? `Request failed (${status})`);
  }
  /** status 0 means we never got an answer (server down, wrong address, no internet) */
  get isNetwork() {
    return this.status === 0;
  }
}

export interface ApiDeps {
  getBase: () => string;
  getToken: () => string | null;
  /** called when a request that carried a token comes back 401 */
  onUnauthorized: () => void;
  fetch?: typeof fetch;
  timeoutMs?: number;
}

export function createApiClient(deps: ApiDeps) {
  async function request<T>(method: string, path: string, body?: unknown, form?: FormData, timeoutMs?: number): Promise<T> {
    const doFetch = deps.fetch ?? fetch;
    const token = deps.getToken();
    const headers: Record<string, string> = {};
    // for a FormData body the browser sets Content-Type itself (it has to add the multipart boundary)
    if (body !== undefined && !form) headers["Content-Type"] = "application/json";
    if (token) headers["Authorization"] = `Bearer ${token}`;

    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), timeoutMs ?? deps.timeoutMs ?? 15_000);
    let res: Response;
    try {
      res = await doFetch(apiUrl(deps.getBase()) + path, {
        method,
        headers,
        body: form ?? (body === undefined ? undefined : JSON.stringify(body)),
        signal: controller.signal,
      });
    } catch {
      throw new ApiError(0, ["Can't reach the server. Check the address and your connection."]);
    } finally {
      clearTimeout(timer);
    }

    let env: Envelope<T> | null = null;
    try {
      env = (await res.json()) as Envelope<T>;
    } catch {
      // not JSON (a proxy error page, for instance)
    }

    // The backend answers "418" when it has errors but forgot to pick a status, so don't trust res.ok alone.
    if (!res.ok || env?.has_errors) {
      if (res.status === 401 && token) deps.onUnauthorized();
      throw new ApiError(res.status, env?.errors ?? [], env?.form_errors ?? {});
    }
    return env?.data as T;
  }

  return {
    get: <T>(path: string) => request<T>("GET", path),
    post: <T>(path: string, body?: unknown) => request<T>("POST", path, body ?? {}),
    put: <T>(path: string, body?: unknown) => request<T>("PUT", path, body ?? {}),
    patch: <T>(path: string, body?: unknown) => request<T>("PATCH", path, body ?? {}),
    del: <T>(path: string) => request<T>("DELETE", path),
    /** multipart upload (a file can take a while, so it gets a long timeout) */
    upload: <T>(path: string, form: FormData) => request<T>("POST", path, undefined, form, 120_000),
  };
}

export type ApiClient = ReturnType<typeof createApiClient>;
