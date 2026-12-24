//! Leave calculations. Every amount is in half days.

use time::{Date, Month};

#[derive(Clone, Copy)]
pub struct Span {
    pub start: Date,
    pub end: Date,
    pub starts_midday: bool,
    pub ends_midday: bool,
}

impl Span {
    /// The part of the span inside `from..=to`; it may be empty, which costs nothing.
    pub fn within(self, from: Date, to: Date) -> Span {
        Span {
            start: self.start.max(from),
            end: self.end.min(to),
            starts_midday: self.starts_midday && self.start >= from,
            ends_midday: self.ends_midday && self.end <= to,
        }
    }
}

pub fn days(from: Date, to: Date) -> impl Iterator<Item = Date> {
    std::iter::successors(Some(from), |d| d.next_day()).take_while(move |d| *d <= to)
}

/// `work_days` are ISO weekday numbers, Monday = 1.
pub fn is_work_day(day: Date, work_days: &[i16]) -> bool {
    work_days.contains(&i16::from(day.weekday().number_from_monday()))
}

/// `None` when the request costs nothing and must be refused.
pub fn request_cost(span: Span, work_days: &[i16], holidays: &[Date]) -> Option<i32> {
    let works = |d: Date| is_work_day(d, work_days) && !holidays.contains(&d);
    let full: i32 = days(span.start, span.end)
        .filter(|d| works(*d))
        .map(|_| 2)
        .sum();
    let cost = full
        - i32::from(span.starts_midday && works(span.start))
        - i32::from(span.ends_midday && works(span.end));
    (cost > 0).then_some(cost)
}

/// Months of `year`, up to `date`, whose 15th has come and falls inside the employment.
fn months(year: i32, hired: Date, last_day: Option<Date>, date: Date) -> i64 {
    (1..=12)
        .filter_map(|m| Date::from_calendar_date(year, Month::try_from(m).ok()?, 15).ok())
        .filter(|d| *d <= date && *d >= hired && last_day.is_none_or(|last| *d <= last))
        .count() as i64
}

fn after_months(annual: i32, months: i64) -> i32 {
    ((2 * i64::from(annual) * months + 12) / 24) as i32
}

/// The pro-rata amount for the whole year, stored on the balance row.
pub fn entitlement(annual: i32, year: i32, hired: Date, last_day: Option<Date>) -> i32 {
    let end = Date::from_ordinal_date(year, 365).unwrap_or(Date::MAX);
    after_months(annual, months(year, hired, last_day, end))
}

/// What the balance row of `year` has accrued by `date`, never more than its `entitled`.
pub fn accrued_by(
    monthly: bool,
    annual: i32,
    entitled: i32,
    year: i32,
    hired: Date,
    last_day: Option<Date>,
    date: Date,
) -> i32 {
    if monthly {
        after_months(annual, months(year, hired, last_day, date)).min(entitled)
    } else {
        entitled
    }
}

/// Booking ahead. `booked` holds (start, cost) of the year's other pending and approved requests;
/// `available_by(date)` is accrued by that date + carried + adjusted.
pub fn can_book(
    booked: &[(Date, i32)],
    new: (Date, i32),
    today: Date,
    available_by: impl Fn(Date) -> i32,
) -> bool {
    let all = || booked.iter().copied().chain([new]);
    all().filter(|q| q.0 >= new.0).all(|q| {
        let used: i32 = all().filter(|r| r.0 <= q.0).map(|r| r.1).sum();
        used <= available_by(today.max(q.0))
    })
}

/// `available` is entitled + carried + adjusted, `used` is taken + pending, of the year before.
pub fn carry_over(available: i32, used: i32, cap: i32) -> i32 {
    (available - used).max(0).min(cap)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WEEK: [i16; 5] = [1, 2, 3, 4, 5];

    fn day(month: u8, day: u8) -> Date {
        Date::from_calendar_date(2027, Month::try_from(month).unwrap(), day).unwrap()
    }

    fn span(start: Date, end: Date, starts_midday: bool, ends_midday: bool) -> Span {
        Span {
            start,
            end,
            starts_midday,
            ends_midday,
        }
    }

    #[test]
    fn holiday_and_weekend_inside_a_request() {
        // Thursday to Tuesday with Monday off: Thursday, Friday, Tuesday.
        let request = span(day(3, 11), day(3, 16), false, false);
        assert_eq!(request_cost(request, &WEEK, &[day(3, 15)]), Some(6));
    }

    #[test]
    fn half_day_edges() {
        let cost = |s, e, sm, em| request_cost(span(s, e, sm, em), &WEEK, &[]);
        let (fri, sat, sun, mon) = (day(3, 12), day(3, 13), day(3, 14), day(3, 15));
        assert_eq!(cost(mon, mon, false, true), Some(1));
        assert_eq!(cost(mon, mon, true, true), None);
        assert_eq!(cost(fri, mon, true, true), Some(2));
        assert_eq!(cost(sat, mon, true, false), Some(2));
        assert_eq!(cost(sat, sun, false, false), None);
        let clipped = span(fri, mon, true, true).within(mon, day(3, 31));
        assert_eq!(request_cost(clipped, &WEEK, &[]), Some(1));
    }

    #[test]
    fn joiners_and_a_full_year() {
        assert_eq!(entitlement(42, 2027, day(5, 10), None), 28);
        assert_eq!(entitlement(42, 2027, day(5, 16), None), 25);
        let by = |date| accrued_by(true, 42, 28, 2027, day(5, 10), None, date);
        assert_eq!((by(day(5, 14)), by(day(5, 15))), (0, 4));
        assert_eq!(by(day(12, 31)), 28);
        for annual in [1, 25, 42, 43] {
            let by = |m| accrued_by(true, annual, annual, 2027, day(1, 1), None, day(m, 15));
            let steps: i32 = (2..=12).map(|m| by(m) - by(m - 1)).sum();
            assert_eq!(by(1) + steps, annual);
        }
    }

    #[test]
    fn early_request_cannot_take_days_a_later_one_relies_on() {
        let available = |date| accrued_by(true, 24, 24, 2027, day(1, 1), None, date);
        let march = (day(3, 22), 2);
        assert!(can_book(&[(day(4, 20), 6)], march, day(1, 4), available));
        assert!(!can_book(&[(day(4, 20), 8)], march, day(1, 4), available));
    }

    #[test]
    fn carry_over_is_capped_and_never_negative() {
        assert_eq!(carry_over(46, 20, 10), 10);
        assert_eq!(carry_over(46, 44, 10), 2);
        assert_eq!(carry_over(46, 50, 10), 0);
    }
}
