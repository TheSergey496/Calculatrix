# Calculatrix input grammar — Phase One

Status: implemented in `calc-parser` / `calc-numeric`. Supersedes nothing; extends nothing yet.

## Two parsing contracts

`calc-parser` exposes two entry points with deliberately different guarantees:

| Entry point | Used for | Contract |
|---|---|---|
| `parse` | evaluation | **Strict.** Rejects incomplete or malformed input with a precise `CalcError`. Never produces editing-only nodes. |
| `parse_editing` | display and editing | **Total.** Never fails and never drops a token. Every intermediate editing state lowers to a structured tree. |

The split is what makes rendering independent of evaluability: the renderer always uses
`parse_editing`, the evaluator always uses `parse`. Complete, valid input parses identically
through both (the editing root additionally spans the whole source so edge whitespace renders).
See `docs/expression-editing.md` for the editing/cursor/rendering architecture.

## Lexical rules

| Token | Rule |
|---|---|
| Number | ASCII digits with at most one `.`, optionally followed by `e`/`E`, an optional sign, and at least one digit. `.5` and `5.` are valid; `.` and `2..3` are not. |
| Operators | `+` `-` `*` `/` |
| Grouping | `(` `)` |
| Whitespace | Any Unicode whitespace, skipped by the parser, preserved for display. |
| Anything else | `Unknown` token, reported as an error with its position by `parse`; preserved as `Invalid` by `parse_editing`. |

Scientific notation is accepted on input specifically so that a displayed result such as
`1.25e-10` can be edited and re-evaluated.

## Precedence

| Level | Construct | Associativity |
|---|---|---|
| 5 | prefix `-` | right (nesting) |
| 3 | `*` `/` | left |
| 1 | `+` `-` | left |
| — | `( … )` | grouping |

`-2*3` is `(-2)*3`. There is no exponent operator in Phase One, so the classic `-2^2`
question does not arise yet; when `^` is added it must bind tighter than prefix `-` and be
right-associative.

## Explicitly unsupported in Phase One

- **Implicit multiplication.** `2(3)` and `2 3` are errors for `parse`. This is deliberate: `2m`
  must mean two metres once units land, and deciding that requires the units phase (ADR D3/D7).
  `parse_editing` still renders such input structurally (as a `Seq` of the adjacent fragments)
  so editing is never lost; it is simply not evaluable.
- `%`, `!`, `^`, `√`, functions, constants, variables, units, degree/radian modes.
- Locale-specific decimal separators on input. Input always uses `.`; the physical keyboard
  maps `,` to `.` as a convenience. Locale-aware display is P2.

## Editing recovery (`parse_editing`)

Recovery is systematic, not a list of special cases. Three editing-only nodes in `calc-domain`
carry every state the strict grammar rejects; the evaluator rejects all three:

- **`Hole`** — a missing operand, rendered as an empty insertion slot. Produced at end of input
  (`5+`), before a closing parenthesis (`(+)`, `(/)`), and before an infix operator that has no
  left operand yet (`+5`, `/5`, `5 * /`). A freshly typed `/` therefore renders as a real
  fraction with an empty denominator immediately.
- **`Invalid`** — a run of source the grammar cannot attach: an invalid number (`2..3`), an
  unknown character (`abc`), a stray top-level `)`, or an over-deep tail. The original text is
  preserved verbatim, styled as invalid, and editable character by character.
- **`Seq`** — adjacent fragments with no grammatical join (`2 3`, `2(3)`, a stray `)` followed by
  more input). Items stay in source order; the gaps between them (operators, parentheses,
  whitespace) are preserved verbatim. A group whose only content is a hole (`()`, `(`) is also a
  `Seq`, so its parentheses stay visible with an editable slot inside.

An unclosed `(` keeps its parenthesis visible through the widened-span mechanism. Consecutive
operators (`5/6 ++++`) become a chain of binary nodes whose right operands are holes, so the
`5/6` fraction survives and every `+` remains visible and editable.

**Invariant:** reconstructing the source from the tree's spans and the gaps between children
reproduces the input exactly — no character is dropped, duplicated or reordered. This is checked
by `calc-parser`'s `assert_lossless` test over a corpus of intermediate states.

## Errors (strict `parse`)

Every error carries a byte offset; messages are 1-based. Variants: `Empty`,
`UnexpectedCharacter`, `InvalidNumber`, `UnexpectedEnd`, `UnmatchedParen`, `ExpectedNumber`,
`ExpectedOperator`, `DivisionByZero`, `Overflow`, `NestingTooDeep`.

Nesting is capped at 64 levels to prevent stack exhaustion. Flat chains are unlimited:
200 additions parse fine, because the infix loop is iterative. `parse_editing` uses the same
cap but, instead of erroring, preserves the over-deep tail as an `Invalid` run so display stays
total.

## Numeric display policy

- Magnitudes in `[1e-9, 1e15)` print with ten decimal places, trailing zeros stripped.
- Outside that window, nine significant digits in scientific notation, trailing zeros stripped.
- `0.1+0.2` displays `0.3`. This is a display rounding policy, not a change to the stored value.
- Non-finite results are rejected as `Overflow` during evaluation; `format_real` renders
  `undefined` / `∞` / `-∞` only if handed such a value directly.
- Every displayed result is valid input.