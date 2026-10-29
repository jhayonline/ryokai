-- Paying from a bank account.
--
-- Not everyone in Ghana keeps their money on a phone. A debit card from a local bank
-- already reaches us through the card channel; this adds the case where there is no
-- card at all and the money moves account to account.
--
-- Added to the type rather than gated behind a flag, because what a customer can
-- actually pick is the payment provider's to declare at runtime — a channel the
-- aggregator has not switched on simply never appears in the list. Keeping that
-- decision out of the schema means enabling it later is configuration, not a
-- migration against a live payments table.

ALTER TYPE payment_channel ADD VALUE IF NOT EXISTS 'bank_transfer';

COMMENT ON TYPE payment_channel IS
    'Every way money can arrive. Which of these a deployment offers is decided by the payment provider at runtime, not here.';
