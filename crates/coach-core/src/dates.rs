//! One way to write a date in a sentence: `14 Nov 2026`, as the screens write it (Step 10bi).

use time::Date;

/// `14 Nov 2026`.
#[must_use]
pub fn day_text(day: Date) -> String {
    let month = day.month().to_string();
    format!("{} {} {}", day.day(), &month[..3], day.year())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s10bi_1_a_day_is_written_the_one_way() {
        let day = Date::from_calendar_date(2026, time::Month::January, 2).unwrap();
        assert_eq!(day_text(day), "2 Jan 2026");
    }
}
