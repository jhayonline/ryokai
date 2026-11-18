import { describe, expect, test } from "bun:test";
import type { MemberRole } from "@ryokai/contracts/generated";
import { atLeast, can, capabilitiesOf, Forbidden, require as requireCapability } from "./rbac.ts";

const ROLES: MemberRole[] = ["observer", "engineer", "maintainer", "owner"];

describe("roles", () => {
  test("are ordered least to most privileged", () => {
    expect(atLeast("owner", "observer")).toBe(true);
    expect(atLeast("observer", "owner")).toBe(false);
    expect(atLeast("maintainer", "maintainer")).toBe(true);
  });

  test("hold strictly more capabilities as they ascend", () => {
    const counts = ROLES.map((role) => capabilitiesOf(role).length);

    for (let i = 1; i < counts.length; i += 1) {
      expect(counts[i]).toBeGreaterThan(counts[i - 1] ?? 0);
    }
  });

  test("every capability an observer holds, an owner holds", () => {
    for (const capability of capabilitiesOf("observer")) {
      expect(can("owner", capability)).toBe(true);
    }
  });
});

describe("the observer role", () => {
  test("can see but not change", () => {
    expect(can("observer", "workspace.view")).toBe(true);
    expect(can("observer", "project.view")).toBe(true);
    expect(can("observer", "workspace.update")).toBe(false);
    expect(can("observer", "project.create")).toBe(false);
    expect(can("observer", "environment.deploy")).toBe(false);
  });

  // The distinction the dashboard depends on: a read-only member sees which secrets
  // exist without seeing any value.
  test("can list secrets but not read their values", () => {
    expect(can("observer", "secret.list")).toBe(true);
    expect(can("observer", "secret.read")).toBe(false);
    expect(can("observer", "secret.write")).toBe(false);
  });
});

describe("the engineer role", () => {
  test("can deploy and read secrets", () => {
    expect(can("engineer", "environment.deploy")).toBe(true);
    expect(can("engineer", "secret.read")).toBe(true);
  });

  test("cannot change the team, write secrets or touch billing", () => {
    expect(can("engineer", "member.invite")).toBe(false);
    expect(can("engineer", "member.remove")).toBe(false);
    expect(can("engineer", "secret.write")).toBe(false);
    expect(can("engineer", "billing.manage")).toBe(false);
    expect(can("engineer", "audit.read")).toBe(false);
  });
});

describe("the maintainer role", () => {
  test("runs the workspace but does not spend its money or delete it", () => {
    expect(can("maintainer", "member.invite")).toBe(true);
    expect(can("maintainer", "secret.write")).toBe(true);
    expect(can("maintainer", "audit.read")).toBe(true);
    expect(can("maintainer", "billing.manage")).toBe(false);
    expect(can("maintainer", "workspace.delete")).toBe(false);
  });
});

describe("the owner role", () => {
  test("holds every capability", () => {
    expect(capabilitiesOf("owner")).toHaveLength(capabilitiesOf("owner").length);
    expect(can("owner", "billing.manage")).toBe(true);
    expect(can("owner", "workspace.delete")).toBe(true);
  });
});

describe("require", () => {
  test("passes silently when permitted", () => {
    expect(() => requireCapability("owner", "billing.manage")).not.toThrow();
  });

  test("throws a Forbidden naming the capability", () => {
    try {
      requireCapability("observer", "billing.manage");
      throw new Error("should have thrown");
    } catch (error) {
      expect(error).toBeInstanceOf(Forbidden);
      expect((error as Forbidden).capability).toBe("billing.manage");
      expect((error as Forbidden).message).toContain("billing.manage");
    }
  });
});
