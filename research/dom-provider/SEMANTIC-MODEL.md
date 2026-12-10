# Semantic extraction model (provider)

Staged pipeline; each stage has one responsibility and its output is
the next stage's only input.

```text
HTML DOM
  -> typed tokens with source spans      (sentence.rs lexer: Part)
  -> clause segmentation                 (per-sentence clauses)
  -> semantic expressions                (per-clause facts)
  -> semantic validation                 (conflicts, applicability)
  -> canonical IR                        (Type / Field / diagnostics)
```

## Entities (extracted independently, per clause)

| Entity | Form in prose | IR destination |
| --- | --- | --- |
| Const | `always “x”`, `must be x` (discriminator fields) | `Type::String.const_value`, `Literal::String` |
| Default | `defaults to x`, `by default, a x …` | `Type::* .default` |
| ConditionalDefault | default under a condition clause | prose kept; `unresolved` diagnostic (no structured default invented) |
| Enumeration | `must be one of …`, `can be …`, `either … or …` | `one_of` (strings or integers) |
| Examples | `for example, …` clause | excluded from enumeration; clause-local |
| Sentinel | `Pass 0 to …` next to an integer enum | `0` appended to `one_of`, never `default` |
| NumericExpr | `6 * 3600`, plain literals, parenthetical annotations | evaluated with checked arithmetic; invalid → diagnostic |
| Predicate | strictly increasing order, length bounds | `semantics::FieldRule` (array-only where applicable) |
| Modality | must / required / should in the same clause | gates Predicate facts |
| Negation | `need not`, `not required`, `never` in the same clause | suppresses the gated fact |
| ConditionalConstraint | `required if …`, `unless …` | `FieldRule::RequiredWhen` etc.; never unconditional |

## Invariants

- I1: any input yields a result or a structured diagnostic; no
  panics, no unchecked arithmetic, no out-of-bounds slicing,
  bounded recursion (parts/clauses are linear scans).
- I2: an enumeration is extracted atomically or not at all; an
  unparsable arithmetic item is never reinterpreted as operands.
- I3: Const/Default/Enumeration are independent facts. Enum may
  carry a default. A const never collapses a multi-value enum.
  Conflicts produce diagnostics, not silent precedence.
- I4: modality, negation, subject and condition bind within one
  clause. Keywords in other sentences/clauses do not combine.
- I5: rules carry explicit type applicability (e.g.
  StrictlyIncreasing only for arrays).
- I6: unsupported/ambiguous constructions stay as prose plus an
  `unresolved` diagnostic; absence of a structured fact is safe.
- I7: original description text is preserved verbatim in IR
  (`description`, `description_md`, `links`) regardless of
  normalization.
- I8: a fact counts as extracted only when present in the exported
  IR (summary/`custom2` serialization), verified by export tests.

## Clause segmentation

A sentence (lexer `Dot`-split) is segmented into clauses at `;`
boundaries. Each clause is evaluated independently for
Const/Default/Enumeration/Examples/Sentinel; Predicate modality
and negation are clause-local. Clause order does not matter for
independent facts; enumeration items keep documented order.

## Diagnostics

`Parsed.diagnostics` collects `SemanticDiagnostic { kind, field,
message }` for: invalid numeric expressions, const/enum conflicts,
unresolved conditional defaults. Kinds: `invalid-numeric-enum`,
`const-enum-conflict`, `unresolved-conditional`.
