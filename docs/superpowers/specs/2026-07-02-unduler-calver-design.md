# Unduler Calendar Versioning Design (Sub-project B2)

- Date: 2026-07-02
- Status: Draft, awaiting review
- Scope of this document: sub-project B2 of Unduler, the second slice of the
  extensibility work (sub-project B)

## 1. Context and vision

Sub-project A delivered one complete vertical slice with exactly one adapter per
port. The VersionScheme port shipped a single implementation, semantic
versioning, but its trait was deliberately shaped to allow alternative schemes
later.

Sub-project B, the extensibility work, was split into three independent
sub-projects, each with its own specification, plan and implementation:

- B1, composable parsers: delivered.
- B2, calendar versioning behind the VersionScheme port: this document.
- B3, the Rhai scripting escape hatch on any port.

B2 delivers a calendar versioning scheme. The user must be able to select
`scheme = "calver"` and drive the next version number from the calendar rather
than from the semantic magnitude of the changes. The format is configuration
driven, in keeping with the unopinionated, pluggable philosophy of the engine.

B2 does not touch the Parser or ChangelogRenderer ports, nor the parsing bricks
delivered by B1. It is confined to the versioning adapter layer, one small
addition to the domain (a Clock port and a calendar date value), the
configuration surface and the composition root wiring.

## 2. What calendar versioning means here

In calendar versioning the version number is built from the current date plus a
counter that disambiguates several releases in the same period. The classic
shapes are `2026.07.0` (year, zero padded month, micro counter) or `2026.07.02`
(year, month, day). See calver.org for the token vocabulary.

The consequence for this engine is that the semantic magnitude of the changes
becomes irrelevant. Under a calendar scheme, any releasable change produces a new
dated version. The distinction between a patch, a minor and a major disappears.
What still matters is the binary question already answered upstream by the
planner: is there anything to release at all?

## 3. The Clock port

### 3.1 Why the VersionScheme signature is not enough

The `VersionScheme` port is:

```rust
pub trait VersionScheme {
    fn next(&self, current: &str, bump: BumpLevel) -> Result<String, DomainError>;
}
```

It carries the current version string and a bump level, but no notion of "now".
Semantic versioning does not need one. Calendar versioning does: the next
version is a function of today's date.

Rather than widen the port signature (which would force a date argument on
`SemverScheme`, which has no use for it), B2 injects the date through a dedicated
port consumed only by the calendar scheme. This keeps the VersionScheme seam
untouched and each adapter honest about its own dependencies.

### 3.2 The port and its value object

```rust
/// A civil date in the proleptic Gregorian calendar, UTC.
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

`CalendarDate` and `Clock` live in the domain (`src/domain/ports.rs` for the
port, alongside the other ports; `CalendarDate` next to it). They are part of the
domain vocabulary, not an adapter detail, because the calendar date is a domain
concept a calendar scheme reasons about.

### 3.3 Implementations

- `SystemClock` (`src/adapters/version/system_clock.rs`): reads the real wall
  clock in UTC via `std::time::SystemTime`, converts the Unix timestamp to a
  civil date with the well known days-to-civil-date algorithm (roughly fifteen
  lines, no new dependency). UTC is a deliberate, documented choice: it makes the
  produced version independent of the machine's local time zone.
- `FixedClock`: a test double returning a preset `CalendarDate`. It makes the
  calendar scheme fully deterministic under test. It lives in test support for
  the version adapters.

The date source is "now", the release time. It is not the date of the latest
commit. This matches the common calendar versioning practice: you version by
when you release, not by when the work was committed.

## 4. The format

### 4.1 Surface

The format is a pattern string in the configuration:

```toml
[versioning]
scheme = "calver"
format = "YYYY.0M.MICRO"   # this is also the default when omitted
```

`scheme = "calver"` without a `format` uses the default `YYYY.0M.MICRO`, so the
common case needs one line.

### 4.2 Tokens

The recognised tokens, following the calver.org vocabulary:

| Token   | Meaning                              | 2026-07-02 |
| ------- | ------------------------------------ | ---------- |
| `YYYY`  | full year                            | `2026`     |
| `YY`    | year since 2000, not padded          | `26`       |
| `0Y`    | year since 2000, zero padded to two  | `26`       |
| `MM`    | month, not padded                    | `7`        |
| `0M`    | month, zero padded to two            | `07`       |
| `DD`    | day, not padded                      | `2`        |
| `0D`    | day, zero padded to two              | `02`       |
| `MICRO` | the in-period counter                | see 5      |

Tokens are matched by longest match at each position. Any character that is not
part of a token is a literal, preserved verbatim, but literals must be
non-alphanumeric (separators and punctuation such as `.` or `-`). This rule
makes typo detection well defined: any run of ASCII letters or digits in the
format must form a recognised token, otherwise it is rejected. So `YYYY.0M.MICRO`,
`YYYY-0M-0D` and `YY.MM` are all valid and the separators are free, while a stray
`YYY` or `MICR0` is an error rather than a silently mis-rendered version. A `v` or
other alphabetic prefix belongs in `project.tag_prefix`, not in the calendar
format.

Week number tokens (`WW`, `0W`) are out of scope for B2 and recorded in the
backlog.

Constraints, enforced at construction and reported as `DomainError::Config`:

- an empty format is an error,
- an alphanumeric run that is not a recognised token is an error (this catches
  typos such as `YYY` or `MICR0`),
- if `MICRO` appears, it must be the last token in the format,
- if `MICRO` appears, it must be immediately preceded by a literal separator,
  so the rendered date prefix always ends in a non-digit and the in-period
  counter cannot over-match into another period's version.

## 5. The next-version algorithm

`CalVerScheme::next(current, bump)` ignores `bump` entirely (the planner has
already decided there is something to release before calling it) and computes:

1. Ask the clock for today's `CalendarDate`.
2. Render the `date_prefix`: the format with every token expanded from the date,
   up to but excluding `MICRO`. For `YYYY.0M.MICRO` on 2026-07-02 the prefix is
   `2026.07.`.
3. Determine the micro counter:
   - if the format has no `MICRO` token, there is no counter;
   - else if `current` starts with `date_prefix`, parse the remainder as an
     integer and use `previous + 1`;
   - else the counter is `0`.
4. Compose the result: `date_prefix` followed by the counter when a `MICRO` token
   is present, otherwise just the fully rendered date.

### 5.1 Worked examples (format `YYYY.0M.MICRO`, today 2026-07-02)

| `current`  | result     | why                                    |
| ---------- | ---------- | -------------------------------------- |
| `2026.07.0`| `2026.07.1`| same period, counter incremented       |
| `2026.06.3`| `2026.07.0`| new period, counter reset              |
| `1.2.3`    | `2026.07.0`| semver history, prefix mismatch, reset |
| `0.0.0`    | `2026.07.0`| starter version, prefix mismatch       |

### 5.2 Migration is graceful

The scheme never parses `current` as a semantic version. It only tests whether
`current` starts with today's `date_prefix` and, if so, reads the trailing
counter. A project migrating from semantic versioning, or a fresh `0.0.0`, simply
fails the prefix test and starts the counter at `0`. No special migration path is
needed.

### 5.3 Collision without a counter

A format with no `MICRO` token (for example `YYYY.0M.0D`) produces the same
version for two releases on the same day. When the computed version equals
`current`, this is reported as `DomainError::Config` with a message that names
the version and suggests adding a `MICRO` token. This turns a silent
"released the same version twice" into a clear, actionable error.

## 6. Configuration

`VersioningConfig` gains an optional `format` field:

```rust
pub struct VersioningConfig {
    #[serde(default = "default_versioning_scheme")]
    pub scheme: String,
    #[serde(default)]
    pub format: Option<String>,
}
```

`format` is meaningful only when `scheme = "calver"`. It is ignored for
`semver`. When `scheme = "calver"` and `format` is absent, the composition root
supplies the default `YYYY.0M.MICRO`.

## 7. Composition root wiring

`build_pipeline` currently rejects any scheme other than `semver`. B2 relaxes
this to select the scheme:

- `semver` (unchanged): `Box::new(SemverScheme)`,
- `calver`: `Box::new(CalVerScheme::new(format, Box::new(SystemClock))?)`, where
  `format` is `config.versioning.format` or the default,
- anything else: the existing clear error, its message updated to list the
  supported schemes (`semver`, `calver`).

The `changelog.template` guard is left exactly as it is. Alternative templates
are not part of B2. Calendar versions are ordinary strings, so the existing Tera
renderer emits them without any change.

## 8. Error handling

All new failure modes reuse the existing `DomainError` variants:

- `DomainError::Config` for an empty format, an unknown token, a `MICRO` that is
  not last, and a same-day collision without a counter,
- `DomainError::InvalidVersion` only if a trailing counter that should be an
  integer cannot be parsed.

No new `DomainError` variant is introduced.

## 9. Testing strategy

Classical test-driven development, state verified through the public seam.

Unit tests for `CalVerScheme`, driven by a `FixedClock`:

- new period yields `.0`,
- same period increments the counter,
- semantic-versioning history (`1.2.3`) resets to `.0`,
- starter `0.0.0` resets to `.0`,
- each token renders correctly (`YYYY`, `YY`, `0Y`, `MM`, `0M`, `DD`, `0D`),
- an unknown token is a construction error,
- an empty format is a construction error,
- `MICRO` not last is a construction error,
- a collision without a `MICRO` token is an error,
- the default format applies when none is given (verified through the wiring).

Unit test for `SystemClock`: a known Unix timestamp converts to the expected
`CalendarDate` (the conversion is pure once the timestamp is fixed).

End-to-end test: a temporary repository configured with `scheme = "calver"`, one
releasable commit, running `preview` (and `release`). Because the real clock is
used, the assertion checks the structure of the produced version with a predicate
(for example it matches `^\d{4}\.\d{2}\.\d+$`) rather than an exact value. The
exact values are pinned by the unit tests with `FixedClock`.

## 10. Out of scope and backlog

- Week number tokens (`WW`, `0W`).
- A `MICRO` token anywhere other than last.
- Local time zone selection for the clock (UTC only in B2).
- Deriving the calendar date from commit dates rather than release time.
- The Rhai scripting escape hatch (sub-project B3).
