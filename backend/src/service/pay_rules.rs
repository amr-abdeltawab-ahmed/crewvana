//! Payroll calculations. Money is `i64` minor units; `None` means out of range.

use super::leave_rules::{days, is_work_day};
use time::Date;

/// `num / den`, rounded half away from zero; `den` is positive.
fn rounded(num: i128, den: i128) -> Option<i64> {
    let half = if num < 0 { -den } else { den };
    i64::try_from((2 * num + half).checked_div(2 * den)?).ok()
}

/// Work days in `from..=to`, holidays included because they are paid.
pub fn work_days_between(from: Date, to: Date, work_days: &[i16]) -> i64 {
    days(from, to)
        .filter(|d| is_work_day(*d, work_days))
        .count() as i64
}

/// `parts` are (monthly amount, paid half days); rounded once. `period` is in half days.
pub fn prorate(parts: &[(i64, i64)], period: i64) -> Option<i64> {
    let sum = parts
        .iter()
        .map(|&(amount, paid)| i128::from(amount) * i128::from(paid))
        .sum();
    rounded(sum, i128::from(period))
}

pub fn percent(amount: i64, bp: i32) -> Option<i64> {
    rounded(i128::from(amount) * i128::from(bp), 10_000)
}

/// Exactly one of `fixed_minor` and `percent_bp` is set, as in the database.
#[derive(Clone, Copy)]
pub struct Component {
    pub deduction: bool,
    pub fixed_minor: Option<i64>,
    pub percent_bp: Option<i32>,
}

pub fn component_amount(c: Component, base: i64, paid: i64, period: i64) -> Option<i64> {
    match c.fixed_minor {
        Some(amount) => prorate(&[(amount, paid)], period),
        None => percent(base, c.percent_bp?),
    }
}

pub fn total(amounts: impl IntoIterator<Item = i64>) -> Option<i64> {
    amounts.into_iter().try_fold(0, i64::checked_add)
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct Bracket {
    pub over_minor: i64,
    pub rate_bp: i32,
}

/// One pay rule on `gross`. `brackets` are in ascending `over_minor` order.
pub fn rule_amount(gross: i64, cap: Option<i64>, brackets: &[Bracket]) -> Option<i64> {
    let base = cap.map_or(gross, |cap| gross.min(cap));
    let sum = brackets
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let top = brackets
                .get(i + 1)
                .map_or(base, |next| base.min(next.over_minor));
            i128::from(top.saturating_sub(b.over_minor).max(0)) * i128::from(b.rate_bp)
        })
        .sum();
    rounded(sum, 10_000)
}

/// `None` when deductions exceed gross: the draft is refused.
pub fn net(gross: i64, deductions: i64) -> Option<i64> {
    gross.checked_sub(deductions).filter(|net| *net >= 0)
}

/// What a month pays before adjustments and pay rules: base + earnings - deduction components.
pub fn month_pay(base: i64, components: &[Component], paid: i64, period: i64) -> Option<i64> {
    components.iter().try_fold(base, |sum, c| {
        let amount = component_amount(*c, base, paid, period)?;
        if c.deduction {
            sum.checked_sub(amount)
        } else {
            sum.checked_add(amount)
        }
    })
}

/// `applied` counts only corrections already in a finalized run; the pending one is replaced.
pub fn correction(recalculated: i64, on_payslip: i64, applied: i64) -> Option<i64> {
    recalculated.checked_sub(on_payslip)?.checked_sub(applied)
}

#[cfg(test)]
mod tests {
    use super::super::leave_rules::{Span, request_cost};
    use super::*;
    use time::Month;

    const WEEK: [i16; 5] = [1, 2, 3, 4, 5];

    fn march(day: u8) -> Date {
        Date::from_calendar_date(2027, Month::March, day).unwrap()
    }

    fn fixed(amount: i64) -> Component {
        Component {
            deduction: false,
            fixed_minor: Some(amount),
            percent_bp: None,
        }
    }

    #[test]
    fn worked_example() {
        let period = 2 * work_days_between(march(1), march(31), &WEEK);
        assert_eq!(period, 46);
        let unpaid = Span {
            start: march(22),
            end: march(22),
            starts_midday: false,
            ends_midday: false,
        };
        let employed = work_days_between(march(15), march(31), &WEEK);
        let paid = 2 * employed - i64::from(request_cost(unpaid, &WEEK, &[]).unwrap());
        assert_eq!(paid, 24);

        let base = prorate(&[(460_000, paid)], period).unwrap();
        assert_eq!(base, 240_000);
        let transport = component_amount(fixed(10_000), base, paid, period).unwrap();
        assert_eq!(transport, 5_217);
        let gross = total([base, transport]).unwrap();
        assert_eq!(gross, 245_217);

        let bracket = |over_minor, rate_bp| Bracket {
            over_minor,
            rate_bp,
        };
        let insurance = rule_amount(gross, Some(500_000), &[bracket(0, 800)]).unwrap();
        assert_eq!(insurance, 19_617);
        let brackets = [
            bracket(0, 0),
            bracket(100_000, 1000),
            bracket(300_000, 2000),
        ];
        let tax = rule_amount(gross, None, &brackets).unwrap();
        assert_eq!(tax, 14_522);
        assert_eq!(net(gross, total([insurance, tax]).unwrap()), Some(211_078));

        // Above the cap and across every bracket.
        assert_eq!(
            rule_amount(600_000, Some(500_000), &[bracket(0, 800)]),
            Some(40_000)
        );
        assert_eq!(rule_amount(400_000, None, &brackets), Some(40_000));
    }

    #[test]
    fn salary_change_mid_month_rounds_once() {
        // Rounding each segment would give 150_002.
        assert_eq!(prorate(&[(100_001, 23), (200_001, 23)], 46), Some(150_001));
        assert_eq!(percent(-5, 5000), Some(-3));
    }

    #[test]
    fn negative_net_is_refused() {
        assert_eq!(net(100, 100), Some(0));
        assert_eq!(net(100, 101), None);
    }

    #[test]
    fn correction_repeats_without_further_change() {
        let components = [
            fixed(10_000),
            Component {
                deduction: true,
                fixed_minor: None,
                percent_bp: Some(1000),
            },
        ];
        let pay = |paid| {
            let base = prorate(&[(460_000, paid)], 46).unwrap();
            month_pay(base, &components, paid, 46).unwrap()
        };
        // One unpaid day approved after the month was finalized.
        let first = correction(pay(44), pay(46), 0).unwrap();
        assert_eq!(first, -18_435);
        assert_eq!(correction(pay(44), pay(46), 0), Some(first));
        assert_eq!(correction(pay(44), pay(46), first), Some(0));
    }
}
