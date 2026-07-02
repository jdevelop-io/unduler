# Calendar Versioning (Sub-project B2) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let the user select `scheme = "calver"` so the next version number is driven by the calendar (a configurable format string plus an in-period counter) instead of the semantic magnitude of the changes.

**Architecture:** Add a `Clock` port and a `CalendarDate` value to the domain, so a date-driven scheme can read "today" without widening the `VersionScheme` signature. A `SystemClock` adapter reads the real UTC date; a `FixedClock` test double makes the scheme deterministic. A `CalverFormat` parses a token pattern (`YYYY`, `0M`, `MICRO`, ...); `CalVerScheme` renders the date prefix, resolves the counter by comparing the current version against that prefix, and implements the existing `VersionScheme` port. The composition root selects `semver` or `calver`.

**Tech Stack:** Rust 2021, `std::time` for the wall clock, `serde`/`toml` (config), `thiserror` (`DomainError`), `assert_cmd`/`predicates` (end-to-end). Ports and adapters layout already in place.

## Global Constraints

- Rust edition 2021, `rust-version = "1.74"`.
- No new crate dependencies. The Unix-timestamp-to-civil-date conversion uses the standard library only (Howard Hinnant's algorithm).
- The `VersionScheme` port (`fn next(&self, current: &str, bump: BumpLevel) -> Result<String, DomainError>`) does not change. `SemverScheme` is untouched.
- The date source is release time ("now"), in UTC. It is not the commit date.
- New failure modes reuse existing `DomainError` variants: `Config` (empty format, unknown token, `MICRO` not last, same-day collision without a counter) and `InvalidVersion` (a trailing counter that is not an integer). No new variant is added.
- `CalendarDate` and `Clock` live in the domain (`src/domain/ports.rs`). `SystemClock`, `CalverFormat` and `CalVerScheme` live under `src/adapters/version/`.
- Commit messages follow gitmoji + Conventional Commits: `<emoji> <type>(<scope>): <summary>`. Write all content in English, no em-dashes.

---

## File Structure

- `src/domain/ports.rs` — MODIFY. Add the `CalendarDate` value object and the `Clock` port.
- `src/adapters/version/system_clock.rs` — CREATE. `SystemClock` reading the real UTC date, plus the private `civil_from_timestamp` conversion.
- `src/adapters/version/calver_scheme.rs` — CREATE. `CalverFormat` (token parsing and prefix rendering), `CalVerScheme` (the `VersionScheme` implementation), and `DEFAULT_FORMAT`.
- `src/adapters/version/mod.rs` — MODIFY. Declare the `system_clock` and `calver_scheme` submodules.
- `src/config/mod.rs` — MODIFY. `VersioningConfig` gains `format: Option<String>`.
- `src/cli/mod.rs` — MODIFY. `build_pipeline` selects the scheme (`semver` or `calver`) and reports a clear error otherwise.
- `tests/e2e.rs` — MODIFY. Add an end-to-end case exercising the `calver` scheme.

---

### Task 1: The Clock port and SystemClock

Add the domain vocabulary for "today" and the real-clock adapter. The testable deliverable is the pure Unix-timestamp-to-civil-date conversion.

**Files:**
- Modify: `src/domain/ports.rs`
- Create: `src/adapters/version/system_clock.rs`
- Modify: `src/adapters/version/mod.rs`
- Test: `src/adapters/version/system_clock.rs` (inline `#[cfg(test)]` module)

**Interfaces:**
- Consumes: `crate::domain::error::DomainError`.
- Produces:
  - `pub struct CalendarDate { pub year: i32, pub month: u32, pub day: u32 }` deriving `Debug, Clone, Copy, PartialEq, Eq`.
  - `pub trait Clock { fn today(&self) -> Result<CalendarDate, DomainError>; }`
  - `pub struct SystemClock;` implementing `Clock`.

- [ ] **Step 1: Add the CalendarDate value and Clock port to the domain**

Append to `src/domain/ports.rs` (the file already imports `DomainError` at the top):

```rust
/// A civil date in the proleptic Gregorian calendar, interpreted as UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarDate {
    pub year: i32,
    pub month: u32, // 1..=12
    pub day: u32,   // 1..=31
}

/// Supplies the current calendar date. Injected into date-driven schemes.
pub trait Clock {
    fn today(&self) -> Result<CalendarDate, DomainError>;
}
```

- [ ] **Step 2: Write the failing test for the conversion**

Create `src/adapters/version/system_clock.rs` with only the test module for now:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::ports::CalendarDate;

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
```

- [ ] **Step 3: Declare the module so the test compiles-and-fails**

Edit `src/adapters/version/mod.rs` to add the new module (keep the existing line):

```rust
pub mod semver_scheme;
pub mod system_clock;
```

- [ ] **Step 4: Run the test to verify it fails**

Run: `cargo test --lib system_clock`
Expected: FAIL to compile with "cannot find function `civil_from_timestamp`" / "cannot find `SystemClock`".

- [ ] **Step 5: Write the implementation**

Insert above the `#[cfg(test)]` module in `src/adapters/version/system_clock.rs`:

```rust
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
```

- [ ] **Step 6: Run the tests to verify they pass**

Run: `cargo test --lib system_clock`
Expected: PASS (4 tests).

- [ ] **Step 7: Commit**

```bash
git add src/domain/ports.rs src/adapters/version/system_clock.rs src/adapters/version/mod.rs
git commit -m "✨ feat(version): add Clock port and SystemClock (UTC civil date)"
```

---

### Task 2: Parse the calver format string

Turn a pattern such as `YYYY.0M.MICRO` into a validated `CalverFormat` that can render the date prefix. No scheme yet.

**Files:**
- Create: `src/adapters/version/calver_scheme.rs`
- Modify: `src/adapters/version/mod.rs`
- Test: `src/adapters/version/calver_scheme.rs` (inline `#[cfg(test)]` module)

**Interfaces:**
- Consumes: `crate::domain::error::DomainError`, `crate::domain::ports::CalendarDate`.
- Produces (crate-internal to the version adapter):
  - `pub const DEFAULT_FORMAT: &str = "YYYY.0M.MICRO";`
  - `struct CalverFormat` with `fn parse(input: &str) -> Result<CalverFormat, DomainError>`, `fn has_micro(&self) -> bool`, `fn render_prefix(&self, date: CalendarDate) -> String` (renders every segment up to, but excluding, `MICRO`; renders all segments when there is no `MICRO`).

- [ ] **Step 1: Write the failing tests**

Create `src/adapters/version/calver_scheme.rs`:

```rust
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
}
```

- [ ] **Step 2: Declare the module so the test compiles-and-fails**

Edit `src/adapters/version/mod.rs` to add the new module:

```rust
pub mod calver_scheme;
pub mod semver_scheme;
pub mod system_clock;
```

- [ ] **Step 3: Run the tests to verify they fail**

Run: `cargo test --lib calver_scheme`
Expected: FAIL to compile with "cannot find type `CalverFormat`".

- [ ] **Step 4: Write the format parser**

Insert above the `#[cfg(test)]` module in `src/adapters/version/calver_scheme.rs`:

```rust
use crate::domain::error::DomainError;
use crate::domain::ports::CalendarDate;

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
```

- [ ] **Step 5: Run the tests to verify they pass**

Run: `cargo test --lib calver_scheme`
Expected: PASS (7 tests).

- [ ] **Step 6: Commit**

```bash
git add src/adapters/version/calver_scheme.rs src/adapters/version/mod.rs
git commit -m "✨ feat(version): parse calver format strings into tokens"
```

---

### Task 3: The CalVerScheme

Implement the `VersionScheme` port on top of `CalverFormat` and a `Clock`. The bump level is ignored; the date and the current version drive the counter.

**Files:**
- Modify: `src/adapters/version/calver_scheme.rs`
- Test: `src/adapters/version/calver_scheme.rs` (extend the `#[cfg(test)]` module)

**Interfaces:**
- Consumes: `CalverFormat`, `DEFAULT_FORMAT`, `crate::domain::change::BumpLevel`, `crate::domain::error::DomainError`, `crate::domain::ports::{Clock, VersionScheme}`.
- Produces:
  - `pub struct CalVerScheme` with `pub fn new(format: &str, clock: Box<dyn Clock>) -> Result<Self, DomainError>` and `impl VersionScheme for CalVerScheme`.

- [ ] **Step 1: Write the failing tests**

Add these to the `#[cfg(test)]` module in `src/adapters/version/calver_scheme.rs` (the module already imports `CalendarDate` and defines `jul2`):

```rust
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
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --lib calver_scheme`
Expected: FAIL to compile with "cannot find type `CalVerScheme`".

- [ ] **Step 3: Write the scheme**

Add these imports to the top of `src/adapters/version/calver_scheme.rs`, next to the existing ones:

```rust
use crate::domain::change::BumpLevel;
use crate::domain::ports::{Clock, VersionScheme};
```

Then insert the scheme after the `CalverFormat` block (above the `#[cfg(test)]` module):

```rust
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
```

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test --lib calver_scheme`
Expected: PASS (14 tests: 7 from Task 2 plus 7 here).

- [ ] **Step 5: Commit**

```bash
git add src/adapters/version/calver_scheme.rs
git commit -m "✨ feat(version): add CalVerScheme driving versions from the calendar"
```

---

### Task 4: The optional calver format in the configuration

Let the user set `format` under `[versioning]`. It is optional and defaults to `None` (the composition root supplies the default format in Task 5).

**Files:**
- Modify: `src/config/mod.rs`
- Test: `src/config/mod.rs` (extend the `#[cfg(test)]` module)

**Interfaces:**
- Produces: `VersioningConfig.format: Option<String>`.

- [ ] **Step 1: Write the failing tests**

Add to the `#[cfg(test)]` module in `src/config/mod.rs`:

```rust
    #[test]
    fn the_calver_format_is_read() {
        let toml = r#"
            [versioning]
            scheme = "calver"
            format = "YYYY.0M.0D"
        "#;
        let config: Config = toml::from_str(toml).unwrap();
        assert_eq!(config.versioning.scheme, "calver");
        assert_eq!(config.versioning.format.as_deref(), Some("YYYY.0M.0D"));
    }

    #[test]
    fn the_format_defaults_to_none() {
        let config: Config = toml::from_str("").unwrap();
        assert!(config.versioning.format.is_none());
    }
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --lib config`
Expected: FAIL to compile with "no field `format` on type `VersioningConfig`".

- [ ] **Step 3: Add the field**

In `src/config/mod.rs`, extend `VersioningConfig`:

```rust
#[derive(Debug, Clone, Deserialize)]
pub struct VersioningConfig {
    #[serde(default = "default_versioning_scheme")]
    pub scheme: String,
    #[serde(default)]
    pub format: Option<String>,
}
```

Then update its `Default` implementation to set the new field:

```rust
impl Default for VersioningConfig {
    fn default() -> Self {
        Self { scheme: default_versioning_scheme(), format: None }
    }
}
```

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test --lib config`
Expected: PASS (existing config tests plus the two new ones).

- [ ] **Step 5: Commit**

```bash
git add src/config/mod.rs
git commit -m "✨ feat(config): add optional calver format field"
```

---

### Task 5: Wire the scheme in the composition root

Replace the hard `semver`-only guard in `build_pipeline` with a selection between `semver` and `calver`, defaulting the calver format and reporting a clear error for anything else.

**Files:**
- Modify: `src/cli/mod.rs`
- Test: `src/cli/mod.rs` (inline `#[cfg(test)]` module)

**Interfaces:**
- Consumes: `crate::adapters::version::calver_scheme::{CalVerScheme, DEFAULT_FORMAT}`, `crate::adapters::version::system_clock::SystemClock`, `crate::adapters::version::semver_scheme::SemverScheme`.
- Produces: `build_pipeline` accepts `scheme = "semver"` and `scheme = "calver"`.

- [ ] **Step 1: Write the failing tests**

Add a test module at the end of `src/cli/mod.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use std::path::Path;

    fn config_with(scheme: &str, format: Option<&str>) -> Config {
        let mut config = Config::default();
        config.versioning.scheme = scheme.to_string();
        config.versioning.format = format.map(|s| s.to_string());
        config
    }

    #[test]
    fn an_unknown_scheme_is_rejected() {
        assert!(build_pipeline(Path::new("."), &config_with("mercurial", None)).is_err());
    }

    #[test]
    fn calver_with_an_invalid_format_is_rejected() {
        assert!(build_pipeline(Path::new("."), &config_with("calver", Some("YYY"))).is_err());
    }

    #[test]
    fn calver_with_the_default_format_builds() {
        assert!(build_pipeline(Path::new("."), &config_with("calver", None)).is_ok());
    }

    #[test]
    fn semver_still_builds() {
        assert!(build_pipeline(Path::new("."), &config_with("semver", None)).is_ok());
    }
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --lib cli`
Expected: FAIL. `calver_with_the_default_format_builds` fails because the current guard rejects every scheme other than `semver`, so `build_pipeline` returns an error where the test expects `Ok`. (`an_unknown_scheme_is_rejected` and `calver_with_an_invalid_format_is_rejected` already pass against the old guard, since both expect an error.)

- [ ] **Step 3: Add the imports**

At the top of `src/cli/mod.rs`, alongside the existing `use crate::adapters::version::semver_scheme::SemverScheme;`:

```rust
use crate::adapters::version::calver_scheme::{CalVerScheme, DEFAULT_FORMAT};
use crate::adapters::version::semver_scheme::SemverScheme;
use crate::adapters::version::system_clock::SystemClock;
```

- [ ] **Step 4: Replace the scheme guard with a selection**

In `src/cli/mod.rs`, delete the leading `semver`-only guard in `build_pipeline`:

```rust
    if config.versioning.scheme != "semver" {
        bail!(
            "unsupported versioning scheme '{}'; sub-project A supports 'semver'",
            config.versioning.scheme
        );
    }
```

and, just before the `let prefix = config.project.tag_prefix.clone();` line, build the scheme:

```rust
    let scheme: Box<dyn VersionScheme> = match config.versioning.scheme.as_str() {
        "semver" => Box::new(SemverScheme),
        "calver" => {
            let format = config.versioning.format.as_deref().unwrap_or(DEFAULT_FORMAT);
            Box::new(CalVerScheme::new(format, Box::new(SystemClock))?)
        }
        other => bail!(
            "unsupported versioning scheme '{other}'; supported schemes: 'semver', 'calver'"
        ),
    };
```

Then, in the `Pipeline` struct literal, replace `scheme: Box::new(SemverScheme),` with `scheme,`.

- [ ] **Step 5: Run the tests to verify they pass**

Run: `cargo test --lib cli`
Expected: PASS (4 tests).

- [ ] **Step 6: Commit**

```bash
git add src/cli/mod.rs
git commit -m "✨ feat(cli): wire the calver scheme in the composition root"
```

---

### Task 6: End-to-end calver release

Prove the whole path from a `calver` configuration to a dated version, on a temporary repository. Because the real clock is used, assert the structure of the version, not an exact value.

**Files:**
- Modify: `tests/e2e.rs`
- Test: `tests/e2e.rs`

**Interfaces:**
- Consumes: the `unduler` binary, the `run_git`/`setup_repo` helpers already in `tests/e2e.rs`.

- [ ] **Step 1: Write the failing test**

Add to `tests/e2e.rs`:

```rust
#[test]
fn preview_uses_the_calver_scheme() {
    let dir = tempfile::tempdir().unwrap();
    setup_repo(dir.path());

    std::fs::write(
        dir.path().join("unduler.toml"),
        "[versioning]\nscheme = \"calver\"\n",
    )
    .unwrap();

    Command::cargo_bin("unduler")
        .unwrap()
        .current_dir(dir.path())
        .arg("preview")
        .assert()
        .success()
        // The current tag is v1.0.0; the calver next version is dated today.
        .stdout(predicate::str::is_match(r"1\.0\.0 -> \d{4}\.\d{2}\.\d+").unwrap())
        .stdout(predicate::str::contains("### Added"));
}
```

Note: `setup_repo` seeds a repository tagged `v1.0.0` with one `feat:` commit, so there is exactly one releasable change and the current version is `1.0.0`.

- [ ] **Step 2: Run the test to verify it fails**

Run: `cargo test --test e2e preview_uses_the_calver_scheme`
Expected: FAIL if the wiring from Task 5 is not yet present. If Tasks 1 to 5 are already committed, this test should pass on first run; in that case treat it as a characterization test and continue.

- [ ] **Step 3: Confirm the test passes**

Run: `cargo test --test e2e preview_uses_the_calver_scheme`
Expected: PASS.

- [ ] **Step 4: Commit**

```bash
git add tests/e2e.rs
git commit -m "✅ test(e2e): release driven by a calver scheme"
```

---

## Final verification

- [ ] **Run the full suite**

Run: `cargo test`
Expected: all library and end-to-end tests pass.

- [ ] **Run clippy**

Run: `cargo clippy --all-targets -- -D warnings`
Expected: no warnings. If `dead_code` fires on `CalverFormat::has_micro` or similar before Task 3 wires it in, that is resolved by the end of Task 5; the final run must be clean.

- [ ] **Confirm formatting**

Run: `cargo fmt --check`
Expected: no diff.
