/**
 * Authorisation.
 *
 * Roles are ordered, and every capability declares the least privileged role that
 * holds it. A table of thresholds rather than a matrix of booleans means adding a
 * capability is one line and cannot accidentally grant it to `observer`.
 *
 * The same ordering exists in Postgres: `member_role` is declared least to most
 * privileged, so `role >= 'maintainer'` is also a valid check in SQL.
 */

import type { MemberRole } from "@ryokai/contracts/generated";

const RANK: Record<MemberRole, number> = {
  observer: 0,
  engineer: 1,
  maintainer: 2,
  owner: 3,
};

export type Capability =
  | "workspace.view"
  | "workspace.update"
  | "workspace.delete"
  | "member.view"
  | "member.invite"
  | "member.change_role"
  | "member.remove"
  | "project.view"
  | "project.create"
  | "project.delete"
  | "environment.view"
  | "environment.create"
  | "environment.deploy"
  | "environment.delete"
  | "secret.list"
  | "secret.read"
  | "secret.write"
  | "billing.view"
  | "billing.manage"
  | "audit.read";

/** The least privileged role that holds each capability. */
const MINIMUM: Record<Capability, MemberRole> = {
  "workspace.view": "observer",
  "member.view": "observer",
  "project.view": "observer",
  "environment.view": "observer",
  "billing.view": "observer",

  // An observer can see that a secret exists, never its value: the name of a secret
  // is part of understanding a deployment, the value is not.
  "secret.list": "observer",

  "project.create": "engineer",
  "environment.create": "engineer",
  "environment.deploy": "engineer",
  "secret.read": "engineer",

  "workspace.update": "maintainer",
  "member.invite": "maintainer",
  "member.change_role": "maintainer",
  "member.remove": "maintainer",
  "project.delete": "maintainer",
  "environment.delete": "maintainer",
  "secret.write": "maintainer",
  "audit.read": "maintainer",

  // Spending money and destroying the workspace stay with the owner.
  "billing.manage": "owner",
  "workspace.delete": "owner",
};

export function can(role: MemberRole, capability: Capability): boolean {
  return RANK[role] >= RANK[MINIMUM[capability]];
}

export function atLeast(role: MemberRole, minimum: MemberRole): boolean {
  return RANK[role] >= RANK[minimum];
}

/** Capabilities a role holds, for the dashboard to hide what it cannot do. */
export function capabilitiesOf(role: MemberRole): Capability[] {
  return (Object.keys(MINIMUM) as Capability[]).filter((capability) => can(role, capability));
}

/**
 * Thrown when a request is authenticated but not permitted. The route layer turns
 * this into a 403 with the capability named, which makes the dashboard's own bugs
 * diagnosable without reading server logs.
 */
export class Forbidden extends Error {
  constructor(readonly capability: Capability) {
    super(`This role cannot ${capability}.`);
    this.name = "Forbidden";
  }
}

export function require(role: MemberRole, capability: Capability): void {
  if (!can(role, capability)) throw new Forbidden(capability);
}
