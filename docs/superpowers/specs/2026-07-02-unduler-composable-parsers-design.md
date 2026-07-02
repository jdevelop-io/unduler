# Unduler Composable Parsers Design (Sub-project B1)

- Date: 2026-07-02
- Status: Draft, awaiting review
- Scope of this document: sub-project B1 of Unduler, the first slice of the
  extensibility work (sub-project B)

## 1. Context and vision

Sub-project A delivered one complete vertical slice with exactly one adapter per
port. The Parser port shipped a single implementation, the Conventional Commits
parser, but its trait was deliberately shaped to allow composition later.

Sub-project B, the extensibility work, was split into three independent
sub-projects, each with its own specification, plan and implementation:

- B1, composable parsers: this document.
- B2, calendar versioning behind the VersionScheme port.
- B3, the Rhai scripting escape hatch on any port.

B1 delivers composable parsers. The user must be able to combine orthogonal
parsing bricks and select one of three pre-wired presets:

- `conventional-commits`, the existing behaviour,
- `gitmoji`, where a leading emoji carries the change type and bump,
- `gitmoji-conventional`, where both a leading emoji and a Conventional Commits
  header are present, the style used by this repository itself (for example
  `sparkles feat(auth): add login`).

B1 does not touch the VersionScheme, ChangelogRenderer or ReleaseExecutor ports,
nor the domain model. It is confined to the parsing adapter layer and the
composition root wiring.

## 2. Composition model

### 2.1 A brick is not a Parser

The `Parser` port (`Commit -> Change`) remains the public seam consumed by the
core. It does not change. Underneath it, B1 introduces a finer abstraction, the
brick, which refines a shared working state instead of producing a complete
`Change`:

```rust
/// Working state threaded through the brick pipeline.
struct ParseContext<'a> {
    commit: &'a Commit,
    header: String,   // remaining header text to interpret; seeded with the first line
    change: Change,   // accumulating result; seeded as kind "other", bump None
}

/// One orthogonal interpretation rule. It consumes what it understands,
/// refines the change, and leaves the rest for the next brick.
trait ParserBrick {
    fn refine(&self, ctx: &mut ParseContext);
}
```

`ParserBrick` and `ParseContext` live in the adapters layer, not in the domain.
They are an implementation detail of the parsing adapters and are invisible to
the core.

### 2.2 ComposedParser

A `ComposedParser` holds a `Vec<Box<dyn ParserBrick>>` and implements the
`Parser` port. Its `parse` method:

1. seeds the context: `header` is the trimmed first line of the commit message,
   `change` is a change of kind "other" with a `None` bump level,
2. folds the bricks over the context in order,
3. if no brick set a description, falls back to the remaining `header` as the
   description, so that no history is silently lost, exactly as the sub-project A
   parser did.

A commit that no brick recognises therefore stays a change of kind "other" with
a `None` bump level and is retained for the changelog under the "other" group.
This preserves the sub-project A invariant that the Parser port never fails.

### 2.3 Refinement rules

"The last brick wins" is made precise field by field. When a brick refines the
accumulating change:

| Field                          | Rule                                                        |
|--------------------------------|-------------------------------------------------------------|
| `kind`, `scope`, `description` | overwrite when the brick has a value (last brick wins)      |
| `bump`                         | monotonic: `max(accumulated, new)`                          |
| `breaking`                     | logical OR: may become true, never returns to false         |
| `references`                   | union                                                       |

The monotonic bump and the OR on `breaking` guarantee that no later brick can
downgrade the significance of a release. This is what keeps
`boom feat: drop v1` a major change even though the `feat` header (minor) is
parsed after the `boom` emoji (major).

### 2.4 Text consumption

A brick may consume the part of `ctx.header` it understands before returning. The
gitmoji brick removes a leading emoji from `header`, so the conventional brick
then sees a clean `feat(auth): add login` and its existing regular expression is
untouched.

## 3. The bricks

### 3.1 Conventional brick

This is the sub-project A `ConventionalCommitsParser` refactored into a
`ParserBrick`. Its header regular expression does not change. It reads
`ctx.header`, sets `kind`, `scope`, `description` and `breaking`, and derives the
bump (`feat` maps to minor, `fix` maps to patch, a breaking marker maps to
major). When the header does not match, the brick leaves the context untouched,
so any other brick or the fallback description still applies. The type-to-bump
mapping is unchanged in B1.

### 3.2 Gitmoji brick

The gitmoji brick carries a built-in table mapping each emoji to a Conventional
Commits kind and a bump level, faithful to gitmoji.dev. It accepts both gitmoji
notations, the Unicode emoji (`sparkles`) and the textual shortcode
(`:sparkles:`).

An extract of the default table:

| Emoji     | Shortcode      | kind                 | bump                |
|-----------|----------------|----------------------|---------------------|
| sparkles  | `:sparkles:`   | feat                 | minor               |
| bug       | `:bug:`        | fix                  | patch               |
| boom      | `:boom:`       | (kind unchanged)     | major and breaking  |
| zap       | `:zap:`        | perf                 | patch               |
| memo      | `:memo:`       | docs                 | none                |
| recycle   | `:recycle:`    | refactor             | none                |
| fire      | `:fire:`       | remove               | patch               |
| ...       | ...            | ...                  | none                |

Behaviour:

- If `ctx.header` begins with a known emoji, the brick removes it from `header`,
  and sets `kind` and `bump` from the table. Because the bump is monotonic, a
  `boom` can raise a later `feat`.
- The `boom` entry is a special case: it sets `breaking` to true and raises the
  bump to major without overwriting `kind`. A `boom` says the change breaks
  compatibility, not which kind of change it is.
- If `ctx.header` begins with an unknown emoji, the brick removes it from
  `header` too, so it does not pollute the description, but sets no `kind` and no
  `bump`.

The mapping is overridable in `unduler.toml`. The user may add or redefine
entries; the user table merges on top of the built-in table per emoji, it is not
a full replacement.

### 3.3 Preset ordering and edge cases

- The `gitmoji-conventional` preset resolves to `[gitmoji, conventional]`. The
  gitmoji brick runs first, removing the emoji and seeding the bump; the
  conventional brick runs second, providing the structured kind, scope and a
  clean description. The monotonic bump keeps `boom feat:` a major change.
- A lone `boom` with no Conventional Commits header (for example
  `boom optimize hot path`) yields `breaking = true`, `kind = "other"` and a
  major bump. This is semantically correct: the change breaks compatibility even
  though its kind stays vague.
- `sparkles feat(auth): add login` yields kind `feat`, scope `auth`, a minor
  bump and the clean description `add login`.
- `memo docs(spec): x` yields kind `docs` and a `None` bump.

## 4. Configuration and wiring

### 4.1 Configuration surface

The `[parser]` block accepts two mutually exclusive forms, plus an optional
gitmoji table override:

```toml
# Form 1, named preset (sugar)
[parser]
preset = "gitmoji-conventional"

# Form 2, explicit brick composition
[parser]
bricks = ["gitmoji", "conventional-commits"]

# Optional gitmoji table override, merged on top of the built-in table
[parser.gitmoji]
":rocket:" = { kind = "deploy", bump = "patch" }
"tada"     = { kind = "feat", bump = "minor" }
```

### 4.2 Preset resolution

Presets are pure aliases for brick lists:

| preset                          | bricks                     |
|---------------------------------|----------------------------|
| `conventional-commits` (default)| `[conventional]`           |
| `gitmoji`                       | `[gitmoji]`                |
| `gitmoji-conventional`          | `[gitmoji, conventional]`  |

Resolution rules:

- `preset` and `bricks` set together is a configuration error that fails fast.
- Neither set defaults to `conventional-commits`.
- An unknown preset name or an unknown brick name is an error that lists the
  valid values.
- An explicit empty list, `bricks = []`, is a configuration error: a parser
  must have at least one brick.

### 4.3 Composition root wiring

The branch of `build_pipeline` that currently calls `bail!` on any preset other
than `conventional-commits` is replaced by a
`build_parser(&config.parser) -> Result<Box<dyn Parser>>` function that:

1. resolves preset or bricks into an ordered list of brick names,
2. instantiates each brick (the gitmoji brick receives the merged table),
3. wraps them in a `ComposedParser`.

The rest of the pipeline (source, scheme, renderer, executor) is unchanged. The
`bail!` branches on `scheme` and `template` remain as they are; they are out of
scope for B1 (calendar versioning is B2).

### 4.4 Backward compatibility

An existing `unduler.toml` with `preset = "conventional-commits"`, and the total
absence of a configuration file, both keep producing exactly today's conventional
parser.

The `ParserConfig` structure evolves as follows:

- `preset: Option<String>` instead of `String` with a serde default,
- `bricks: Option<Vec<String>>`,
- `gitmoji: HashMap<String, GitmojiRule>`, where `GitmojiRule` holds a `kind` and
  a `bump`.

All new fields carry `#[serde(default)]`. The default resolution moves from the
serde layer to `build_parser`, so that the wiring can distinguish "neither preset
nor bricks set" from "preset set explicitly".

## 5. Error handling

Error handling is consistent with sub-project A:

- Any composition error (both `preset` and `bricks` set, an unknown preset or
  brick name, a malformed gitmoji override) is a configuration error that fails
  fast with a clear message listing the valid values.
- Parsing a commit never fails, which is the Parser port invariant. An
  unrecognised commit stays a change of kind "other" with a `None` bump level and
  is retained for the changelog.

### 5.1 Known limitations

- A `BREAKING CHANGE:` footer is only honoured by the conventional brick when
  its header matches. Under the pure `gitmoji` preset there is no conventional
  brick, so a `BREAKING CHANGE:` footer is inert; signal a breaking change with
  the `boom` emoji instead. This matches sub-project A's behaviour and is not a
  regression.
- Under the gitmoji presets, the gitmoji brick treats a leading run of
  non-ASCII characters as an emoji token. A description that begins with a
  non-ASCII word (for example an accented word) will have that leading run
  stripped. Placing the usual space between the emoji and the text, which is
  the normal convention, avoids this.
- A gitmoji table override always sets a kind and derives the breaking flag
  from a major bump. It cannot express "breaking without changing the kind"
  the way the built-in `boom` entry does.

## 6. Testing strategy

Test-driven development, classical style, verifying behaviour through the public
interface, in the same spirit as sub-project A.

- Bricks in isolation, through `Parser` and `ComposedParser` with in-memory
  commits and no real git repository. Gitmoji cases: Unicode emoji, the
  `:sparkles:` shortcode, a lone `boom`, an unknown emoji (removed, kind "other"),
  and a table override.
- Composition: the nodal case `boom feat: drop v1` stays major thanks to the
  monotonic bump; `sparkles feat(auth): add login` yields the clean description
  `add login` with the emoji removed; `memo docs(spec): x` yields kind docs and a
  `None` bump.
- A brick contract test that every brick must satisfy: a brick never lowers the
  bump and never clears `breaking`. This is the guard rail for the refinement
  rules.
- Configuration resolution: presets map to the expected brick lists; `preset` and
  `bricks` together is an error; unknown names are errors; the default is
  conventional.
- Non-regression: the existing conventional parser tests pass unchanged, since
  the conventional brick is the same engine.
- End to end: a `preview` case on a temporary repository with
  gitmoji-conventional commits (the style of this repository) asserts the correct
  next version.

## 7. Rust module layout

B1 extends the existing `adapters/parser` module:

```
adapters/parser/
  mod.rs            # ParserBrick trait, ParseContext, ComposedParser, resolve_bricks()
  conventional.rs   # ConventionalBrick (refactor of the current parser)
  gitmoji.rs        # GitmojiBrick, built-in table, override merging
```

The `Parser` port and the `Change` model do not change. Rendering stays
normalised, with no icon field. `ParserBrick` and `ParseContext` stay in the
adapters layer, an implementation detail of the parsing adapters, invisible to
the core.

## 8. Out of scope

- Calendar versioning (sub-project B2) and the Rhai scripting escape hatch
  (sub-project B3).
- Surfacing the emoji in the rendered changelog. Rendering stays normalised in
  B1; an emoji rendering option on the template may be added later without
  changing the domain model.
- Any change to the VersionScheme, ChangelogRenderer or ReleaseExecutor ports.
- Configurable type-to-bump mapping for the conventional brick; it stays as it is
  in B1.

## 9. Resolved decisions

- Composition model: a refining pipeline. Each brick refines a shared context;
  the order in the preset sets precedence.
- Refinement rules: structural fields (kind, scope, description) follow last
  brick wins; bump is monotonic and breaking is a logical OR, so no brick can
  downgrade a release.
- Gitmoji table: a built-in table faithful to gitmoji.dev, overridable per emoji
  in `unduler.toml`.
- Emoji rendering: normalised by default; the emoji drives the kind and bump then
  disappears from the changelog.
- Configuration surface: named presets as sugar over an explicit brick list; the
  two forms are mutually exclusive.
