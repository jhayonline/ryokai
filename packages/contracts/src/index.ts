export * from "./spec.ts";
export { contract } from "./domain.ts";
export type * from "./generated/domain.ts";

// The generated enums and entity interfaces are types; the price list is data. It is
// exported by name rather than widening the line above to a value export, so what the
// application pulls in at runtime stays something a reader can see at a glance.
export { RATES, type Rate } from "./generated/domain.ts";
