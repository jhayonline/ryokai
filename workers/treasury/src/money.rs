//! The arithmetic, with no database anywhere near it.
//!
//! Usage accrues in micropesewas and the ledger is in whole pesewas, so every
//! settlement has a remainder. What happens to that remainder is the difference
//! between a bill that adds up and one that does not, which is why it lives in a
//! module that can be tested exhaustively rather than inline in a transaction.

/// A millionth of a pesewa. The unit the meter accrues in.
pub const MICROPESEWAS_PER_PESEWA: i64 = 1_000_000;

/// What one settlement owes, and what it leaves behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settlement {
    /// Whole pesewas to debit. Never negative.
    pub pesewas: i64,
    /// Sub-pesewa usage carried to the next settlement. Always less than a pesewa.
    pub carry: i64,
}

/// Turns accrued micropesewas plus a carried remainder into a debit.
///
/// Truncates towards zero and carries the rest, so the customer is never charged for
/// a fraction of a pesewa they have not yet used — and the platform never loses it
/// either. Rounding instead of carrying would move money on every pass, in the same
/// direction every time, which over a month of minute-resolution settlements is not
/// a rounding error but a policy nobody chose.
#[must_use]
pub fn settle(accrued_micropesewas: i64, carry: i64) -> Settlement {
    let total = accrued_micropesewas.saturating_add(carry);

    if total <= 0 {
        return Settlement {
            pesewas: 0,
            carry: total.max(0),
        };
    }

    Settlement {
        pesewas: total / MICROPESEWAS_PER_PESEWA,
        carry: total % MICROPESEWAS_PER_PESEWA,
    }
}

/// Whether a balance has run out.
///
/// Zero counts as run out. The minute that crossed the line is still owed, so a
/// balance may be slightly negative by the time this is asked.
#[must_use]
pub const fn is_exhausted(balance_pesewas: i64) -> bool {
    balance_pesewas <= 0
}

/// How many days the balance funds at the current rate, if it is spending at all.
///
/// `None` when nothing is being spent: an idle workspace does not run out, and
/// reporting it as "0 days left" would be a false alarm at three in the morning.
#[must_use]
pub fn days_remaining(balance_pesewas: i64, daily_burn_pesewas: i64) -> Option<f64> {
    if daily_burn_pesewas <= 0 {
        return None;
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "a projection in days, shown to one decimal; the money itself stays integral"
    )]
    Some((balance_pesewas.max(0) as f64) / (daily_burn_pesewas as f64))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_pesewa_is_debited_and_the_rest_is_kept() {
        let settlement = settle(2_500_000, 0);
        assert_eq!(settlement.pesewas, 2);
        assert_eq!(settlement.carry, 500_000);
    }

    #[test]
    fn usage_too_small_to_bill_is_never_lost() {
        // A nano minute is 69,444 micropesewas — far less than a pesewa. Rounding it
        // away would make the smallest size free; rounding it up would charge a
        // pesewa a minute for it.
        let settlement = settle(69_444, 0);
        assert_eq!(settlement.pesewas, 0);
        assert_eq!(settlement.carry, 69_444);
    }

    #[test]
    fn settling_often_and_settling_rarely_reach_the_same_total() {
        // The property the carry exists for. A thousand minutes of nano compute must
        // cost the same whether the treasury ran every minute or once at the end.
        const MINUTE: i64 = 69_444;
        const MINUTES: i64 = 1_000;

        let mut carry = 0;
        let mut piecemeal = 0;
        for _ in 0..MINUTES {
            let settlement = settle(MINUTE, carry);
            piecemeal += settlement.pesewas;
            carry = settlement.carry;
        }

        let at_once = settle(MINUTE * MINUTES, 0);

        assert_eq!(piecemeal, at_once.pesewas);
        assert_eq!(carry, at_once.carry);
        // And the total charged plus what is still carried is exactly what accrued.
        assert_eq!(
            piecemeal * MICROPESEWAS_PER_PESEWA + carry,
            MINUTE * MINUTES
        );
    }

    #[test]
    fn nothing_accrued_debits_nothing() {
        assert_eq!(
            settle(0, 0),
            Settlement {
                pesewas: 0,
                carry: 0
            }
        );
        // And a carry alone is not a reason to write a ledger entry.
        assert_eq!(settle(0, 400_000).pesewas, 0);
        assert_eq!(settle(0, 400_000).carry, 400_000);
    }

    #[test]
    fn a_balance_at_zero_has_run_out() {
        assert!(is_exhausted(0));
        assert!(is_exhausted(-15));
        assert!(!is_exhausted(1));
    }

    #[test]
    fn an_idle_workspace_is_not_running_out() {
        // Reporting "0 days remaining" for a workspace spending nothing would wake
        // somebody up for no reason.
        assert_eq!(days_remaining(0, 0), None);
        assert_eq!(days_remaining(5_000, 0), None);
        assert_eq!(days_remaining(5_000, 1_000), Some(5.0));
    }
}
