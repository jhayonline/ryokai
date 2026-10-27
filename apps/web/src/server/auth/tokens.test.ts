import { describe, expect, test } from "bun:test";
import { createHmac } from "node:crypto";

// The only setting this code reads. Nothing here is set that another test file in
// the same process might depend on: bun runs them together, and a placeholder
// DATABASE_URL left in the environment is a database connection somebody else fails
// to make.
const KEY = Buffer.alloc(32, 7);
process.env["TOKEN_SIGNING_KEY"] = KEY.toString("base64");

const { mintAccessToken, verifyAccessToken, newOpaqueToken, hashOpaqueToken } = await import(
  "./tokens.ts"
);

const USER = "11111111-1111-4111-8111-111111111111";
const SESSION = "22222222-2222-4222-8222-222222222222";

const b64u = (value: object): string =>
  Buffer.from(JSON.stringify(value), "utf8").toString("base64url");

describe("access tokens", () => {
  test("round-trip carries the user and session", () => {
    const claims = verifyAccessToken(mintAccessToken(USER, SESSION));

    expect(claims?.sub).toBe(USER);
    expect(claims?.sid).toBe(SESSION);
    expect(claims?.exp).toBeGreaterThan(claims?.iat ?? 0);
  });

  test("a tampered payload is rejected", () => {
    const [header, , signature] = mintAccessToken(USER, SESSION).split(".") as [
      string,
      string,
      string,
    ];
    const forged = b64u({
      sub: "33333333-3333-4333-8333-333333333333",
      sid: SESSION,
      iat: Math.floor(Date.now() / 1000),
      exp: Math.floor(Date.now() / 1000) + 600,
    });

    expect(verifyAccessToken(`${header}.${forged}.${signature}`)).toBeNull();
  });

  test("a tampered signature is rejected", () => {
    const token = mintAccessToken(USER, SESSION);
    const [header, payload] = token.split(".") as [string, string, string];
    const wrong = Buffer.alloc(32, 9).toString("base64url");

    expect(verifyAccessToken(`${header}.${payload}.${wrong}`)).toBeNull();
  });

  test("a truncated token is rejected", () => {
    const [header, payload] = mintAccessToken(USER, SESSION).split(".") as [string, string];

    expect(verifyAccessToken(`${header}.${payload}`)).toBeNull();
    expect(verifyAccessToken("")).toBeNull();
    expect(verifyAccessToken("....")).toBeNull();
  });

  // The attack a permissive JWT library enables: a token whose header asks the
  // verifier not to check anything. Here the header is rejected even when the
  // signature over it is genuinely ours.
  test("alg: none is rejected even when correctly signed", () => {
    const header = b64u({ alg: "none", typ: "JWT" });
    const payload = b64u({
      sub: USER,
      sid: SESSION,
      iat: Math.floor(Date.now() / 1000),
      exp: Math.floor(Date.now() / 1000) + 600,
    });
    const signature = createHmac("sha256", KEY)
      .update(`${header}.${payload}`)
      .digest()
      .toString("base64url");

    expect(verifyAccessToken(`${header}.${payload}.${signature}`)).toBeNull();
  });

  test("an unsigned alg: none token is rejected", () => {
    const header = b64u({ alg: "none", typ: "JWT" });
    const payload = b64u({ sub: USER, sid: SESSION, iat: 0, exp: 9_999_999_999 });

    expect(verifyAccessToken(`${header}.${payload}.`)).toBeNull();
  });

  test("an expired token is rejected", () => {
    const issued = new Date("2026-10-27T09:00:00Z");
    const token = mintAccessToken(USER, SESSION, issued);
    const muchLater = new Date("2026-10-27T12:00:00Z");

    expect(verifyAccessToken(token, issued)).not.toBeNull();
    expect(verifyAccessToken(token, muchLater)).toBeNull();
  });

  test("a token issued far in the future is rejected", () => {
    const token = mintAccessToken(USER, SESSION, new Date("2027-01-01T00:00:00Z"));

    expect(verifyAccessToken(token, new Date("2026-10-27T09:00:00Z"))).toBeNull();
  });

  test("a token signed with another key is rejected", () => {
    const header = b64u({ alg: "HS256", typ: "JWT" });
    const payload = b64u({ sub: USER, sid: SESSION, iat: 0, exp: 9_999_999_999 });
    const signature = createHmac("sha256", Buffer.alloc(32, 1))
      .update(`${header}.${payload}`)
      .digest()
      .toString("base64url");

    expect(verifyAccessToken(`${header}.${payload}.${signature}`)).toBeNull();
  });
});

describe("opaque tokens", () => {
  test("are unique and hash stably", () => {
    const first = newOpaqueToken();
    const second = newOpaqueToken();

    expect(first.token).not.toBe(second.token);
    expect(first.hash.equals(hashOpaqueToken(first.token))).toBe(true);
    expect(first.hash.equals(second.hash)).toBe(false);
  });

  test("hash to 32 bytes and never contain the token", () => {
    const { token, hash } = newOpaqueToken();

    expect(hash.byteLength).toBe(32);
    expect(hash.toString("base64url")).not.toBe(token);
  });
});
