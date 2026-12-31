import { describe, expect, it, vi } from "vitest";
import { ApiError, createApiClient } from "./client";

function setup(response: () => Promise<Response>, token: string | null = "tok") {
  const fetchMock = vi.fn(response);
  const onUnauthorized = vi.fn();
  const api = createApiClient({
    getBase: () => "http://srv",
    getToken: () => token,
    onUnauthorized,
    fetch: fetchMock as unknown as typeof fetch,
  });
  return { api, fetchMock, onUnauthorized };
}
const json = (status: number, body: unknown) =>
  Promise.resolve(new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } }));
const ok = <T,>(data: T) => ({ has_errors: false, errors: [], form_errors: {}, data });

describe("api client", () => {
  it("unwraps the envelope, builds the url and sends the bearer token", async () => {
    const { api, fetchMock } = setup(() => json(200, ok({ hello: "world" })));
    expect(await api.get<{ hello: string }>("/auth/me")).toEqual({ hello: "world" });
    const [url, init] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
    expect(url).toBe("http://srv/api/v1/auth/me");
    expect((init.headers as Record<string, string>).Authorization).toBe("Bearer tok");
  });

  it("sends JSON bodies and no auth header without a token", async () => {
    const { api, fetchMock } = setup(() => json(200, ok(null)), null);
    await api.post("/auth/login", { email: "a@b.c", password: "pw" });
    const [, init] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
    expect(init.body).toBe(JSON.stringify({ email: "a@b.c", password: "pw" }));
    expect((init.headers as Record<string, string>).Authorization).toBeUndefined();
    expect((init.headers as Record<string, string>)["Content-Type"]).toBe("application/json");
  });

  it("turns field errors into an ApiError", async () => {
    const { api } = setup(() =>
      json(400, { has_errors: true, errors: [], form_errors: { password: ["too short"] }, data: null }));
    const err = (await api.post("/auth", {}).catch((e: unknown) => e)) as ApiError;
    expect(err).toBeInstanceOf(ApiError);
    expect(err.status).toBe(400);
    expect(err.formErrors.password).toEqual(["too short"]);
    expect(err.message).toBe("too short");
  });

  it("treats the backend's 418 'errors but status OK' as a failure", async () => {
    const { api } = setup(() => json(418, { has_errors: true, errors: ["nope"], form_errors: {}, data: null }));
    await expect(api.get("/x")).rejects.toMatchObject({ status: 418, errors: ["nope"] });
  });

  it("calls onUnauthorized for a 401 that carried a token, but not for a failed login", async () => {
    const withToken = setup(() => json(401, { has_errors: true, errors: ["unauthorized"], form_errors: {}, data: null }));
    await expect(withToken.api.get("/auth/me")).rejects.toBeInstanceOf(ApiError);
    expect(withToken.onUnauthorized).toHaveBeenCalledTimes(1);

    const noToken = setup(() => json(401, { has_errors: true, errors: ["bad"], form_errors: {}, data: null }), null);
    await expect(noToken.api.post("/auth/login", {})).rejects.toBeInstanceOf(ApiError);
    expect(noToken.onUnauthorized).not.toHaveBeenCalled();
  });

  it("reports network failures with status 0", async () => {
    const { api } = setup(() => Promise.reject(new TypeError("fetch failed")));
    const err = (await api.get("/x").catch((e: unknown) => e)) as ApiError;
    expect(err).toBeInstanceOf(ApiError);
    expect(err.isNetwork).toBe(true);
  });

  it("survives a non-JSON error page", async () => {
    const { api } = setup(() => Promise.resolve(new Response("<html>bad gateway</html>", { status: 502 })));
    await expect(api.get("/x")).rejects.toMatchObject({ status: 502 });
  });

  it("uploads a FormData body without forcing a JSON content type", async () => {
    const { api, fetchMock } = setup(() => json(200, ok({ id: "a1" })));
    const form = new FormData();
    form.append("file", new File(["hi"], "note.txt"));
    expect(await api.upload<{ id: string }>("/channels/c1/attachments", form)).toEqual({ id: "a1" });
    const [url, init] = fetchMock.mock.calls[0] as unknown as [string, RequestInit];
    expect(url).toBe("http://srv/api/v1/channels/c1/attachments");
    expect(init.method).toBe("POST");
    expect(init.body).toBe(form);
    expect((init.headers as Record<string, string>)["Content-Type"]).toBeUndefined(); // the browser adds the multipart boundary
  });
});
