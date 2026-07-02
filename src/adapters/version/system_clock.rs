use std::time::{SystemTime, UNIX_EPOCH};

use crate::domain::error::DomainError;
use crate::domain::ports::{CalendarDate, Clock};

/// Reads the real wall clock, in UTC.
pub struct SystemClock;

impl Clock for SystemClock {
    fn today(&self) -> Result<CalendarDate, DomainError> {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| DomainError::Io(e.to_string()))?
            .as_secs() as i64;
        Ok(civil_from_timestamp(secs))
    }
}

/// Convert a Unix timestamp in seconds to a UTC civil date.
/// Howard Hinnant's civil-from-days algorithm; valid for the full range.
fn civil_from_timestamp(secs: i64) -> CalendarDate {
    let days = secs.div_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097; // [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32; // [1, 12]
    let year = if month <= 2 { y + 1 } else { y };
    CalendarDate { year: year as i32, month, day }
}

#[cfg(test)]
mod tests {
    use crate::domain::ports::CalendarDate;
    use super::*;

    #[test]
    fn epoch_is_1970_01_01() {
        assert_eq!(
            civil_from_timestamp(0),
            CalendarDate { year: 1970, month: 1, day: 1 }
        );
    }

    #[test]
    fn a_known_date_converts() {
        // 2024-01-01T00:00:00Z
        assert_eq!(
            civil_from_timestamp(1_704_067_200),
            CalendarDate { year: 2024, month: 1, day: 1 }
        );
    }

    #[test]
    fn handles_a_leap_day() {
        // 2024-02-29T00:00:00Z
        assert_eq!(
            civil_from_timestamp(1_709_164_800),
            CalendarDate { year: 2024, month: 2, day: 29 }
        );
    }

    #[test]
    fn the_system_clock_returns_a_date() {
        assert!(SystemClock.today().is_ok());
    }
}
