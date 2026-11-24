# Payments

Ryokai takes money through one aggregator, presented as several channels. Adding a
second aggregator — or a channel an existing one switches on — is configuration rather
than a rewrite, because everything downstream works on one flattened shape.

## Turning Paystack on

Create a Paystack account for Ghana, then set one variable:

```sh
# the Rust backend deployment's secret store
PAYSTACK_SECRET_KEY="sk_live_..."
```

That is the whole switch. With it set, the platform uses Paystack; without it, the
sandbox provider. The choice is made once at startup rather than per request, so a
deployment cannot be half on one and half on the other — and so the webhook endpoint
verifies against the same secret the charge was started with.

Point Paystack's webhook at:

```
https://<your-domain>/api/webhooks/payments
```

Nothing else needs configuring. The endpoint verifies the signature itself, and the
role behind it cannot move money even if that check were ever wrong.

### Before taking real money

- **Confirm the current levies.** Ghana's transaction levies and Paystack's own fees
  change. The top-up flow says a fee applies on top; check what it actually is and
  make the wording specific. A customer who tops up ₵50, sees ₵50 credited, and finds
  something else on their phone will open a ticket, and they will be right to.
- **Use a test key first.** `sk_test_...` behaves identically here, including the
  signature scheme, so the whole path can be exercised before anything is live.

## What a customer can choose

| Channel | What it is | Needs a phone number |
| --- | --- | --- |
| MTN MoMo | Prompt on the phone | yes |
| Telecel Cash | Prompt on the phone | yes |
| AT Money | Prompt on the phone | yes |
| Card | Visa or Mastercard, from a Ghanaian bank or abroad | no |
| Bank transfer | Straight from a bank account | no |

A card is the ordinary way someone who keeps their money in a bank pays — a debit card
from any Ghanaian bank settles exactly like a foreign one. It is not a diaspora
option, and the interface does not treat it as an afterthought.

**Which of these appear is the provider's to decide**, not the schema's. The provider
declares what it can settle and the list is built from that, so a method the aggregator
has not switched on never appears and is refused by the API if asked for anyway.
Offering something that fails at the last step is worse than not offering it: the
customer has already decided to pay by then.

A Ghanaian Paystack account settles mobile money and cards. Bank transfer is a channel
Paystack runs in some markets and not this one; when it is enabled, it becomes one
entry in `CHANNELS` in `apps/web/src/backend/integrations/payments.rs` rather than a
migration.

## How the money actually moves

1. A customer presses a button. The web tier writes a **pending** `top_up` **before**
   calling the provider, because a delivery can arrive before that call returns.
2. The provider takes the payment — a phone prompt for mobile money, its own hosted
   page for a card or a transfer. Ryokai never renders a card form, which keeps it
   outside the card-data compliance boundary for no loss.
3. The provider posts a webhook. The endpoint **verifies the signature against the raw
   bytes** and appends the delivery to `payment_events`. It credits nothing.
4. The **treasury** matches the delivery to the top-up, credits the wallet and writes
   a ledger entry — in one transaction, under the wallet's row lock.

The browser redirect is not the source of truth. Customers close tabs.

### Why the endpoint is safe to expose

A free-money endpoint needs two things: a missing signature check, **and** a role that
can credit. The signature is verified, and the role behind the endpoint cannot write
the ledger or move a balance at all — it is denied by grant, and `db/tests` asserts it.
Removing the second condition independently of the first is what makes a public URL
acceptable here.

### Why a retry cannot credit twice

Two guards. The treasury checks whether the top-up already succeeded, and a unique
index on `ledger_entries (top_up_id)` makes a second credit impossible even if two
treasuries raced on the same delivery.

`ON CONFLICT DO NOTHING` is deliberately absent from `payment_events`. The clause reads
the arbiter index, so Postgres requires SELECT, and granting that would let a bug in a
request handler enumerate every customer's payments. The insert is attempted and the
unique violation is treated as the success it is.

## The pending state

Chosen deliberately, as section 7 of the architecture asks. Mobile money confirmation
takes tens of seconds and the customer is often standing there because their
environment is suspended, so the flow shows a **genuine pending state** and says they
can leave the page.

Credit is never optimistic. On a prepaid product that is a hole: anyone willing to
abandon a charge can spend money that never arrived, and the reversal path is exactly
the code least likely to be exercised before it matters.

## Testing it without an account

Locally the console does all of this for you: with `PAYMENTS_SANDBOX_SECRET` set and no
Paystack key, **Billing → Top up** records the pending top-up and then shows an
approve/decline step in place of the phone prompt. Approving sends the same signed
delivery below through the real webhook, and the treasury (`deploy/local/workers.sh
run`) credits it within seconds.

The sandbox provider signs the way Paystack does — HMAC over the raw body, compared in
constant time — so the signature check, the one control that cannot be deferred, is
exercised rather than stubbed.

```sh
# Start a top-up through the API, then confirm it as the provider would:
BODY='{"id":"dlv-1","event":"charge.success","data":{"reference":"<reference>","status":"success","amount":1000,"fees":19,"channel":"mobile_money","account":"0241234567"}}'
SIG=$(printf '%s' "$BODY" | openssl dgst -sha256 -hmac "$PAYMENTS_SANDBOX_SECRET" -hex | awk '{print $2}')

curl -X POST http://localhost:3001/api/webhooks/payments \
  -H 'Content-Type: application/json' -H "x-ryokai-signature: $SIG" -d "$BODY"
```

Change a byte of the body and the same signature is refused, which is the attack this
exists to stop: a genuine ₵10 delivery replayed with the amount raised.
