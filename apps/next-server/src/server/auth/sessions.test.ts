/**
 * Session rotation against a real Postgres.
 *
 * The reuse path is the reason these tests exist: it is a sequence of states across
 * two tables under a row lock, and it cannot be verified by reading the code.
 */

import { afterAll, beforeAll, describe, expect, test } from "bun:test";

process.env["TOKEN_SIGNING_KEY"] = Buffer.alloc(32, 3).toString("base64");
process.env["DATABASE_URL"] ??= "postgresql://ryokai_app:ryokai@127.0.0.1:55432/ryokai";
process.env["REDIS_URL"] ??= "redis://127.0.0.1:56379";
process.env["APP_ORIGIN"] ??= "http://localhost:3000";

const { unscoped } = await import("../db.ts");
const { createSession, revokeAllSessions, revokeSession, rotateRefreshToken, sessionIsLive } =
  await import("./sessions.ts");
const { verifyAccessToken } = await import("./tokens.ts");

let userId: string;

beforeAll(async () => {
  const [user] = await unscoped()<{ id: string }[]>`
    INSERT INTO users (email, name)
    VALUES (${`sessions-${process.pid}@example.test`}, 'Session Test')
    RETURNING id
  `;
  if (user === undefined) throw new Error("could not seed user");
  userId = user.id;
});

afterAll(async () => {
  await unscoped()`DELETE FROM users WHERE id = ${userId}`;
  await unscoped().end();
});

describe("creating a session", () => {
  test("issues an access token bound to the session", async () => {
    const issued = await createSession(userId, { userAgent: "test", ipAddress: "10.0.0.1" });
    const claims = verifyAccessToken(issued.accessToken);

    expect(claims?.sub).toBe(userId);
    expect(claims?.sid).toBe(issued.sessionId);
    expect(issued.refreshToken).toHaveLength(43); // 32 bytes, base64url
    expect(issued.refreshTokenExpiresAt.getTime()).toBeGreaterThan(Date.now());

    await revokeSession(issued.sessionId, "signed_out");
  });
});

describe("rotation", () => {
  test("exchanges a refresh token for a fresh pair", async () => {
    const first = await createSession(userId);
    const result = await rotateRefreshToken(first.refreshToken);

    expect(result.outcome).toBe("rotated");
    if (result.outcome !== "rotated") throw new Error("unreachable");

    expect(result.tokens.sessionId).toBe(first.sessionId);
    expect(result.tokens.refreshToken).not.toBe(first.refreshToken);
    expect(verifyAccessToken(result.tokens.accessToken)?.sub).toBe(userId);

    await revokeSession(first.sessionId, "signed_out");
  });

  test("records the replacement chain", async () => {
    const first = await createSession(userId);
    await rotateRefreshToken(first.refreshToken);

    const chain = await unscoped()<{ consumedAt: Date | null; replacedById: string | null }[]>`
      SELECT consumed_at, replaced_by_id FROM refresh_tokens
      WHERE session_id = ${first.sessionId}
      ORDER BY issued_at
    `;

    expect(chain).toHaveLength(2);
    expect(chain[0]?.consumedAt).not.toBeNull();
    expect(chain[0]?.replacedById).not.toBeNull();
    expect(chain[1]?.consumedAt).toBeNull();

    await revokeSession(first.sessionId, "signed_out");
  });

  test("rejects an unknown token", async () => {
    expect((await rotateRefreshToken("not-a-real-token")).outcome).toBe("rejected");
  });

  test("rejects a token whose session was revoked", async () => {
    const issued = await createSession(userId);
    await revokeSession(issued.sessionId, "signed_out");

    expect((await rotateRefreshToken(issued.refreshToken)).outcome).toBe("rejected");
  });
});

describe("reuse detection", () => {
  test("a second use of the same token revokes the whole session", async () => {
    const first = await createSession(userId);
    const rotated = await rotateRefreshToken(first.refreshToken);
    if (rotated.outcome !== "rotated") throw new Error("expected a rotation");

    // The thief's copy, presented after the legitimate holder already rotated.
    const replay = await rotateRefreshToken(first.refreshToken);

    expect(replay.outcome).toBe("reuse_detected");
    if (replay.outcome !== "reuse_detected") throw new Error("unreachable");
    expect(replay.sessionId).toBe(first.sessionId);
    expect(replay.userId).toBe(userId);

    expect(await sessionIsLive(first.sessionId)).toBe(false);

    const [session] = await unscoped()<{ revokedReason: string }[]>`
      SELECT revoked_reason FROM sessions WHERE id = ${first.sessionId}
    `;
    expect(session?.revokedReason).toBe("refresh_token_reuse");
  });

  test("the legitimate holder's live token stops working too", async () => {
    const first = await createSession(userId);
    const rotated = await rotateRefreshToken(first.refreshToken);
    if (rotated.outcome !== "rotated") throw new Error("expected a rotation");

    await rotateRefreshToken(first.refreshToken); // the replay

    // Revoking only the replayed token would leave the thief's access in place
    // beside the victim's, so the descendant must be dead as well.
    expect((await rotateRefreshToken(rotated.tokens.refreshToken)).outcome).toBe("rejected");
  });
});

describe("revoking every session", () => {
  test("can spare the one making the request", async () => {
    const keep = await createSession(userId);
    const alsoKeep = await createSession(userId);
    const third = await createSession(userId);

    const revoked = await revokeAllSessions(userId, "password_changed", keep.sessionId);

    expect(revoked).toBeGreaterThanOrEqual(2);
    expect(await sessionIsLive(keep.sessionId)).toBe(true);
    expect(await sessionIsLive(alsoKeep.sessionId)).toBe(false);
    expect(await sessionIsLive(third.sessionId)).toBe(false);

    await revokeSession(keep.sessionId, "signed_out");
  });

  test("revokes all of them when nothing is spared", async () => {
    const one = await createSession(userId);
    const two = await createSession(userId);

    await revokeAllSessions(userId, "administrative");

    expect(await sessionIsLive(one.sessionId)).toBe(false);
    expect(await sessionIsLive(two.sessionId)).toBe(false);
  });
});
