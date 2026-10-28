export * from "./spec.ts";
export { contract } from "./domain.ts";
export type * from "./generated/domain.ts";

// The generated enums and entity interfaces are types; the price list is data. It is
// exported by name rather than widening the line above to a value export, so what the
// application pulls in at runtime stays something a reader can see at a glance.
export { RATES, type Rate } from "./generated/domain.ts";

// The enum value arrays, for the handful of places that validate an incoming string
// against them. Exported by name for the same reason as the price list above.
export { PAYMENT_CHANNEL, BUDGET_ACTION, LEDGER_KIND } from "./generated/domain.ts";
