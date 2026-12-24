import { describe, expect, it } from "vitest";
import { apiUrl, gatewayUrl, mediaUrl, normalizeBase } from "./endpoints";

describe("normalizeBase", () => {
  it("cleans up what people type", () => {
    expect(normalizeBase("  https://chat.example.com/  ")).toBe("https://chat.example.com");
    expect(normalizeBase("chat.example.com")).toBe("https://chat.example.com");
    expect(normalizeBase("localhost:8000")).toBe("http://localhost:8000");
    expect(normalizeBase("192.168.1.20:8000/")).toBe("http://192.168.1.20:8000");
    expect(normalizeBase("https://example.com/fishcord/")).toBe("https://example.com/fishcord");
  });
  it("rejects nonsense", () => {
    expect(normalizeBase("")).toBeNull();
    expect(normalizeBase("ftp://example.com")).toBeNull();
    expect(normalizeBase("http://")).toBeNull();
  });
});

describe("urls", () => {
  it("builds api, gateway and media urls", () => {
    expect(apiUrl("http://h:8000")).toBe("http://h:8000/api/v1");
    expect(gatewayUrl("http://h:8000")).toBe("ws://h:8000/api/v1/gateway");
    expect(gatewayUrl("https://h/fishcord")).toBe("wss://h/fishcord/api/v1/gateway");
    expect(mediaUrl("http://h", "avatars/a.png")).toBe("http://h/media/avatars/a.png");
    expect(mediaUrl("http://h", "/media/attachments/a.png")).toBe("http://h/media/attachments/a.png");
  });
});
