# Calculatrix input grammar — Phase One

Status: implemented in `calc-parser` / `calc-numeric`. Supersedes nothing; extends nothing yet.

## Lexical rules

| Token | Rule |
|---|---|
| Number | ASCII digits with at most one `.`, optionally followed by `e`/`E`, an optional sign, and at least one digit. `.5` and `5.` are valid; `.` and `2..3` are not. |
| Operators | `+` `-` `*` `/` |
| Grouping | `(` `)` |
| Whitespace | Any Unicode whitespace, skipped by the parser, preserved for display. |
| Anything else | `Unknown` token, reported as an error with its position. |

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

- **Implicit multiplication.** `2(3)` and `2 3` are errors. This is deliberate: `2m` must mean
  two metres once units land, and deciding that requires the units phase (ADR D3/D7).
- `%`, `!`, `^`, `√`, functions, constants, variables, units, degree/radian modes.
- Locale-specific decimal separators on input. Input always uses `.`; the physical keyboard
  maps `,` to `.` as a convenience. Locale-aware display is P2.

## Errors

Every error carries a byte offset; messages are 1-based. Variants: `Empty`,
`UnexpectedCharacter`, `InvalidNumber`, `UnexpectedEnd`, `UnmatchedParen`, `ExpectedNumber`,
`ExpectedOperator`, `DivisionByZero`, `Overflow`, `NestingTooDeep`.

Nesting is capped at 64 levels to prevent stack exhaustion. Flat chains are unlimited:
200 additions parse fine, because the infix loop is iterative.

## Numeric display policy

- Magnitudes in `[1e-9, 1e15)` print with ten decimal places, trailing zeros stripped.
- Outside that window, nine significant digits in scientific notation, trailing zeros stripped.
- `0.1+0.2` displays `0.3`. This is a display rounding policy, not a change to the stored value.
- Non-finite results are rejected as `Overflow` during evaluation; `format_real` renders
  `undefined` / `∞` / `-∞` only if handed such a value directly.
- Every displayed result is valid input.