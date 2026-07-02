use crate::domain::change::BumpLevel;
use crate::domain::error::DomainError;
use crate::domain::ports::CalendarDate;
use crate::domain::ports::{Clock, VersionScheme};

/// The default calendar format used when none is configured.
pub const DEFAULT_FORMAT: &str = "YYYY.0M.MICRO";

/// The tokens recognised in a calendar format, longest spelling first so that
/// `YYYY` wins over `YY` during matching.
const TOKENS: &[(&str, Token)] = &[
    ("YYYY", Token::FullYear),
    ("MICRO", Token::Micro),
    ("YY", Token::ShortYear),
    ("0Y", Token::PaddedYear),
    ("MM", Token::Month),
    ("0M", Token::PaddedMonth),
    ("DD", Token::Day),
    ("0D", Token::PaddedDay),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    FullYear,
    ShortYear,
    PaddedYear,
    Month,
    PaddedMonth,
    Day,
    PaddedDay,
    Micro,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Segment {
    Literal(String),
    Token(Token),
}

/// A parsed calendar format: a sequence of literals and date tokens.
pub struct CalverFormat {
    segments: Vec<Segment>,
    has_micro: bool,
}

impl CalverFormat {
    /// Parse a format string. Tokens are matched by longest spelling; any run
    /// of ASCII letters or digits that is not a recognised token is rejected,
    /// which turns typos into clear errors. Literals must be non-alphanumeric.
    pub fn parse(input: &str) -> Result<CalverFormat, DomainError> {
        if input.is_empty() {
            return Err(DomainError::Config("calver format must not be empty".into()));
        }

        let mut segments: Vec<Segment> = Vec::new();
        let mut has_micro = false;
        let mut rest = input;

        while !rest.is_empty() {
            if let Some((spelling, token)) = TOKENS.iter().find(|(s, _)| rest.starts_with(s)) {
                if *token == Token::Micro {
                    has_micro = true;
                }
                segments.push(Segment::Token(*token));
                rest = &rest[spelling.len()..];
                continue;
            }

            let c = rest.chars().next().expect("rest is non-empty");
            if c.is_ascii_alphanumeric() {
                return Err(DomainError::Config(format!(
                    "unknown token in calver format near '{rest}'"
                )));
            }
            match segments.last_mut() {
                Some(Segment::Literal(text)) => text.push(c),
                _ => segments.push(Segment::Literal(c.to_string())),
            }
            rest = &rest[c.len_utf8()..];
        }

        let micro_is_last = segments
            .last()
            .map(|s| *s == Segment::Token(Token::Micro))
            .unwrap_or(false);
        if has_micro && !micro_is_last {
            return Err(DomainError::Config(
                "the MICRO token must be the last token in a calver format".into(),
            ));
        }

        if has_micro {
            let preceded_by_literal = segments.len() >= 2
                && matches!(segments[segments.len() - 2], Segment::Literal(_));
            if !preceded_by_literal {
                return Err(DomainError::Config(
                    "the MICRO token must be preceded by a literal separator in a calver format"
                        .into(),
                ));
            }
        }

        Ok(CalverFormat { segments, has_micro })
    }

    pub fn has_micro(&self) -> bool {
        self.has_micro
    }

    /// Render every segment up to (but excluding) MICRO. With no MICRO token,
    /// this renders the whole format.
    pub fn render_prefix(&self, date: CalendarDate) -> String {
        let mut out = String::new();
        for segment in &self.segments {
            match segment {
                Segment::Token(Token::Micro) => break,
                Segment::Token(token) => out.push_str(&render_token(*token, date)),
                Segment::Literal(text) => out.push_str(text),
            }
        }
        out
    }
}

fn render_token(token: Token, date: CalendarDate) -> String {
    let short_year = date.year - 2000;
    match token {
        Token::FullYear => date.year.to_string(),
        Token::ShortYear => short_year.to_string(),
        Token::PaddedYear => format!("{short_year:02}"),
        Token::Month => date.month.to_string(),
        Token::PaddedMonth => format!("{:02}", date.month),
        Token::Day => date.day.to_string(),
        Token::PaddedDay => format!("{:02}", date.day),
        Token::Micro => String::new(),
    }
}

/// Calendar versioning: the next version is built from today's date plus an
/// in-period counter. The bump level is irrelevant here; the planner has
/// already decided there is something to release.
pub struct CalVerScheme {
    format: CalverFormat,
    clock: Box<dyn Clock>,
}

impl CalVerScheme {
    pub fn new(format: &str, clock: Box<dyn Clock>) -> Result<Self, DomainError> {
        Ok(Self { format: CalverFormat::parse(format)?, clock })
    }
}

impl VersionScheme for CalVerScheme {
    fn next(&self, current: &str, _bump: BumpLevel) -> Result<String, DomainError> {
        let date = self.clock.today()?;
        let prefix = self.format.render_prefix(date);

        if !self.format.has_micro() {
            if prefix == current {
                return Err(DomainError::Config(format!(
                    "calver produced the same version '{prefix}'; add a MICRO token to the format"
                )));
            }
            return Ok(prefix);
        }

        let micro = match current.strip_prefix(&prefix) {
            Some(rest) => {
                let previous: u64 = rest.parse().map_err(|_| {
                    DomainError::InvalidVersion(
                        current.to_string(),
                        "calver micro counter is not an integer".to_string(),
                    )
                })?;
                previous + 1
            }
            None => 0,
        };
        Ok(format!("{prefix}{micro}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ports::CalendarDate;

    fn jul2() -> CalendarDate {
        CalendarDate { year: 2026, month: 7, day: 2 }
    }

    #[test]
    fn default_format_has_micro_and_renders_prefix() {
        let f = CalverFormat::parse("YYYY.0M.MICRO").unwrap();
        assert!(f.has_micro());
        assert_eq!(f.render_prefix(jul2()), "2026.07.");
    }

    #[test]
    fn full_date_without_micro_renders_everything() {
        let f = CalverFormat::parse("YYYY-0M-0D").unwrap();
        assert!(!f.has_micro());
        assert_eq!(f.render_prefix(jul2()), "2026-07-02");
    }

    #[test]
    fn short_tokens_are_not_padded() {
        let f = CalverFormat::parse("YY.MM.DD").unwrap();
        assert_eq!(f.render_prefix(jul2()), "26.7.2");
    }

    #[test]
    fn padded_tokens_pad_to_two_digits() {
        let d = CalendarDate { year: 2007, month: 3, day: 5 };
        assert_eq!(CalverFormat::parse("0Y").unwrap().render_prefix(d), "07");
        assert_eq!(CalverFormat::parse("0M.0D").unwrap().render_prefix(d), "03.05");
        assert_eq!(CalverFormat::parse("YY.MM.DD").unwrap().render_prefix(d), "7.3.5");
    }

    #[test]
    fn an_empty_format_is_an_error() {
        assert!(CalverFormat::parse("").is_err());
    }

    #[test]
    fn an_unknown_token_is_an_error() {
        assert!(CalverFormat::parse("YYY").is_err());
        assert!(CalverFormat::parse("MICR0").is_err());
    }

    #[test]
    fn micro_must_be_the_last_token() {
        assert!(CalverFormat::parse("MICRO.YYYY").is_err());
    }

    #[test]
    fn micro_must_be_preceded_by_a_literal_separator() {
        assert!(CalverFormat::parse("YYYY.MMMICRO").is_err());
    }

    #[test]
    fn a_lone_micro_token_is_an_error() {
        assert!(CalverFormat::parse("MICRO").is_err());
    }

    #[test]
    fn the_default_format_still_parses_with_the_separator_guard() {
        assert!(CalverFormat::parse("YYYY.0M.MICRO").is_ok());
    }

    use crate::domain::change::BumpLevel;
    use crate::domain::error::DomainError;
    use crate::domain::ports::{Clock, VersionScheme};

    struct FixedClock(CalendarDate);
    impl Clock for FixedClock {
        fn today(&self) -> Result<CalendarDate, DomainError> {
            Ok(self.0)
        }
    }

    fn scheme(format: &str, date: CalendarDate) -> CalVerScheme {
        CalVerScheme::new(format, Box::new(FixedClock(date))).unwrap()
    }

    #[test]
    fn a_new_period_starts_the_counter_at_zero() {
        let s = scheme("YYYY.0M.MICRO", jul2());
        assert_eq!(s.next("2026.06.3", BumpLevel::None).unwrap(), "2026.07.0");
    }

    #[test]
    fn the_same_period_increments_the_counter() {
        let s = scheme("YYYY.0M.MICRO", jul2());
        assert_eq!(s.next("2026.07.0", BumpLevel::Patch).unwrap(), "2026.07.1");
        assert_eq!(s.next("2026.07.9", BumpLevel::Patch).unwrap(), "2026.07.10");
    }

    #[test]
    fn semver_history_resets_the_counter() {
        let s = scheme("YYYY.0M.MICRO", jul2());
        assert_eq!(s.next("1.2.3", BumpLevel::Major).unwrap(), "2026.07.0");
    }

    #[test]
    fn the_starter_version_resets_the_counter() {
        let s = scheme("YYYY.0M.MICRO", jul2());
        assert_eq!(s.next("0.0.0", BumpLevel::Minor).unwrap(), "2026.07.0");
    }

    #[test]
    fn the_bump_level_does_not_change_the_result() {
        let s = scheme("YYYY.0M.MICRO", jul2());
        assert_eq!(s.next("2026.07.4", BumpLevel::Major).unwrap(), "2026.07.5");
        assert_eq!(s.next("2026.07.4", BumpLevel::None).unwrap(), "2026.07.5");
    }

    #[test]
    fn a_same_day_collision_without_micro_is_an_error() {
        let s = scheme("YYYY.0M.0D", jul2());
        assert_eq!(s.next("1.0.0", BumpLevel::Patch).unwrap(), "2026.07.02");
        assert!(s.next("2026.07.02", BumpLevel::Patch).is_err());
    }

    #[test]
    fn a_non_integer_counter_is_an_error() {
        let s = scheme("YYYY.0M.MICRO", jul2());
        assert!(s.next("2026.07.x", BumpLevel::Patch).is_err());
    }
}
