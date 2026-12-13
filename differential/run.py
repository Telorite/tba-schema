#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Offline discovery harness for a small, reviewed synthetic corpus only."""
import argparse
import hashlib
import importlib.metadata as metadata
import json
from pathlib import Path
import platform
import struct
import subprocess
import sys
from decimal import Decimal, InvalidOperation
from fractions import Fraction

import fastjsonschema
from jsonschema import Draft7Validator
from referencing import Registry

ROOT = Path(__file__).resolve().parents[1]
CORPUS = ROOT / "fixtures/differential/draft7.json"
DRAFT7_URI = "http://json-schema.org/draft-07/schema#"

# Synthetic-corpus baseline (S1.7 gate integrity): a silent corpus truncation,
# reclassification, expectation flip, or count-preserving replacement must
# fail the gate, not merely shrink or preserve denominators. The pinned
# SHA-256 covers the exact corpus bytes (ids, schema/instance strings,
# expected, draft7_expected and rationales), so aggregate-count-preserving
# tampering is still a baseline regression. Update these constants only in
# the same change that intentionally alters fixtures/differential/draft7.json.
BASELINE_CASES = 104
BASELINE_DECIDABLE = 52
BASELINE_UNSUPPORTED = 52
BASELINE_OFFICIAL_KNOWN = 104
BASELINE_MIN_SEMANTIC_COVERAGE = 52
BASELINE_CORPUS_SHA256 = "b2d55620d105abca423718507634009e71428abef5e110f415c4e1749cee2ca9"

# Keywords whose values are schemas (single / map / array positions). Literal
# positions (const/enum/default/examples) and unknown keywords are never
# traversed as schemas.
SCHEMA_SINGLE_KEYS = {
    "additionalItems", "additionalProperties", "contains", "propertyNames",
    "not", "if", "then", "else",
}
SCHEMA_MAP_KEYS = {"properties", "patternProperties", "dependencies"}
SCHEMA_ARRAY_KEYS = {"allOf", "anyOf", "oneOf"}


class Num(str):
    """Raw JSON number token; avoids int/float conversion in the policy scan."""


def _canon(token):
    """Canonical decimal form: zero | (neg, nonzero digits, e10).

    Zero is decided before exponent parsing, so 0e<huge> is exactly zero.
    Exponents with more than 38 significant digits are marked overflow; any
    nonzero token with such an exponent is outside every comparison domain.
    """
    neg = token.startswith("-")
    body = token[1:] if neg else token
    lower = body.lower()
    if "e" in lower:
        mantissa, _, exp_str = body.partition("e" if "e" in body else "E")
        exp, overflow = _parse_exp(exp_str)
    else:
        mantissa, exp, overflow = body, 0, False
    int_part, _, frac_part = mantissa.partition(".")
    digits = (int_part + frac_part).lstrip("0")
    if not digits:
        return {"zero": True, "neg": False, "digits": "", "e10": 0, "overflow": False}
    e10 = exp - len(frac_part)
    trimmed = digits.rstrip("0")
    e10 += len(digits) - len(trimmed)
    return {"zero": False, "neg": neg, "digits": trimmed, "e10": e10, "overflow": overflow}


def _parse_exp(text):
    if not text:
        return 0, True
    neg = text[0] == "-"
    digits = text.lstrip("+-")
    if not digits or not digits.isdigit():
        return 0, True
    digits = digits.lstrip("0") or "0"
    if len(digits) > 38:
        return (-(10**38) if neg else 10**38), True
    value = int(digits)
    return (-value if neg else value), False


def _abs_ge_threshold(token, threshold):
    """|token| >= threshold_digits under exact decimal arithmetic."""
    c = _canon(token)
    if c["zero"]:
        return False
    if c["overflow"]:
        return True
    adjusted = len(c["digits"]) + c["e10"]
    if adjusted != len(threshold):
        return adjusted > len(threshold)
    if len(c["digits"]) >= len(threshold):
        return c["digits"][: len(threshold)] >= threshold
    padded = c["digits"] + "0" * (len(threshold) - len(c["digits"]))
    return padded >= threshold


def _f64(token):
    try:
        value = float(token)
    except (ValueError, OverflowError):
        return None
    return value if value == value and value not in (float("inf"), float("-inf")) else None


def _int_value(token):
    try:
        return int(token)
    except (ValueError, OverflowError):
        return None


def _is_float_form(token):
    return "." in token or "e" in token.lower()


def _exact_eq(a, b):
    ca, cb = _canon(a), _canon(b)
    if ca["overflow"] or cb["overflow"]:
        return None
    if ca["zero"] or cb["zero"]:
        return ca["zero"] and cb["zero"]
    return ca["neg"] == cb["neg"] and ca["digits"] == cb["digits"] and ca["e10"] == cb["e10"]


def _int_eq_f64(integer, value):
    if value is None or not value.is_integer():
        return False
    return int(value) == integer


def _py_eq(a, b):
    """CPython json + jsonschema comparison: int/int exact, float/float f64,
    mixed exact mathematical compare between the int and the float value."""
    a_int = not _is_float_form(a)
    b_int = not _is_float_form(b)
    if a_int and b_int:
        va, vb = _int_value(a), _int_value(b)
        if va is None or vb is None:
            return None
        return va == vb
    if not a_int and not b_int:
        fa, fb = _f64(a), _f64(b)
        if fa is None or fb is None:
            return None
        return fa == fb
    if a_int:
        integer, value = _int_value(a), _f64(b)
    else:
        integer, value = _int_value(b), _f64(a)
    if integer is None or value is None:
        return None
    return _int_eq_f64(integer, value)


def _cmp_value(token):
    """serde_json arbitrary_precision branch used by jsonschema cmp::equal:
    as_u64, else as_i64, else as_f64."""
    if not _is_float_form(token):
        value = _int_value(token)
        if value is None:
            return None
        if not token.startswith("-") and 0 <= value <= 2**64 - 1:
            return ("u64", value)
        if token.startswith("-") and -(2**63) <= value <= 0:
            return ("i64", value)
    value = _f64(token)
    if value is None:
        return None
    return ("f64", value)


def _cmp_eq(a, b):
    va, vb = _cmp_value(a), _cmp_value(b)
    if va is None or vb is None:
        return None
    ta, xa = va
    tb, xb = vb
    if ta == "u64" and tb == "u64":
        return xa == xb
    if ta == "i64" and tb == "i64":
        return xa == xb
    if ta == "u64" and tb == "i64":
        return xb >= 0 and xa == xb
    if ta == "i64" and tb == "u64":
        return xa >= 0 and xa == xb
    if ta == "u64" and tb == "f64":
        return _int_eq_f64(xa, xb)
    if ta == "i64" and tb == "f64":
        return _int_eq_f64(xa, xb)
    if ta == "f64" and tb == "u64":
        return _int_eq_f64(xb, xa)
    if ta == "f64" and tb == "i64":
        return _int_eq_f64(xb, xa)
    return xa == xb


def _scalar_eq(a, b):
    fa, fb = _f64(a), _f64(b)
    if fa is None or fb is None:
        return None
    return abs(fa - fb) < sys.float_info.epsilon


def _unsafe_pair(a, b, kind):
    ca, cb = _canon(a), _canon(b)
    if ca["overflow"] or cb["overflow"]:
        return True
    exact = _exact_eq(a, b)
    python = _py_eq(a, b)
    rust = _scalar_eq(a, b) if kind == "scalar" else _cmp_eq(a, b)
    if python is None or rust is None:
        return True
    return not (exact == python == rust)


def _exact_key(token):
    c = _canon(token)
    if c["overflow"]:
        return None
    if c["zero"]:
        return (False, "", 0)
    return (c["neg"], c["digits"], c["e10"])


def _exact_repr(value):
    """Structural Draft 7 equality representation; None when a number has an
    exponent outside the canonical domain (already Unsupported elsewhere)."""
    if isinstance(value, Num):
        key = _exact_key(str(value))
        return None if key is None else ("num", key)
    if isinstance(value, bool):
        return ("bool", value)
    if value is None:
        return ("null",)
    if isinstance(value, str):
        return ("str", value)
    if isinstance(value, list):
        items = []
        for item in value:
            rep = _exact_repr(item)
            if rep is None:
                return None
            items.append(rep)
        return ("array", tuple(items))
    if isinstance(value, dict):
        items = []
        for key, item in value.items():
            rep = _exact_repr(item)
            if rep is None:
                return None
            items.append((key, rep))
        return ("object", tuple(sorted(items)))
    return None


def _serde_token(token):
    """serde_json arbitrary_precision normalizes the integer token -0 to 0;
    float-form -0.0 keeps its sign."""
    if not _is_float_form(token) and _canon(token)["zero"]:
        return "0"
    return token


def _hash_repr(value):
    """Structural model of jsonschema's HashedValue contribution. Numbers use
    as_f64 bits first (then as_u64/as_i64, else nothing), arrays recurse in
    order, objects are order-independent. Equal contributions imply equal
    hashes; different contributions may still collide in AHashSet, so the
    classifier conservatively marks them Unsupported rather than reasoning
    about collisions."""
    if isinstance(value, Num):
        token = _serde_token(str(value))
        number = _f64(token)
        if number is not None:
            return ("f64", struct.pack(">d", number))
        if not _is_float_form(token):
            integer = _int_value(token)
            if integer is not None:
                if not token.startswith("-") and 0 <= integer <= 2**64 - 1:
                    return ("u64", integer)
                if token.startswith("-") and -(2**63) <= integer <= 0:
                    return ("i64", integer)
        return ("unit",)
    if isinstance(value, bool):
        return ("bool", value)
    if value is None:
        return ("null",)
    if isinstance(value, str):
        return ("str", value)
    if isinstance(value, list):
        return ("array", tuple(_hash_repr(item) for item in value))
    if isinstance(value, dict):
        return ("object", tuple(sorted((key, _hash_repr(item)) for key, item in value.items())))
    return ("other",)


def _arrays(value):
    if isinstance(value, list):
        yield value
        for item in value:
            yield from _arrays(item)
    elif isinstance(value, dict):
        for item in value.values():
            yield from _arrays(item)


def _unique_hash_unsupported(instance):
    """uniqueItems with more than 15 elements partitions by HashedValue hash
    before applying cmp::equal. Exactly-equal values with different hash
    contributions are distinct in that lane, so the domain is Unsupported."""
    for array in _arrays(instance):
        if len(array) <= 15:
            continue
        # Group by exact value instead of comparing every pair: only the
        # first hash contribution per exact value needs to be retained.
        first_hash_by_exact = {}
        for item in array:
            exact = _exact_repr(item)
            if exact is None:
                continue
            hashed = _hash_repr(item)
            if exact in first_hash_by_exact:
                if first_hash_by_exact[exact] != hashed:
                    return True
            else:
                first_hash_by_exact[exact] = hashed
    return False


def _nums(value):
    if isinstance(value, Num):
        yield str(value)
    elif isinstance(value, dict):
        for item in value.values():
            yield from _nums(item)
    elif isinstance(value, list):
        for item in value:
            yield from _nums(item)


def _walk_keys(value):
    """(has_ref, has_float_bound, has_bound, has_multiple, has_exclusive).

    Schema-aware traversal for bound/multipleOf flags: only actual schema
    positions are inspected, so bound-shaped keys inside const/enum/default/
    examples literals are data, not keywords. "$ref" is the one deliberate
    exception: fastjsonschema's compiler scans the whole schema document
    for references (including literal positions) and tries to resolve them,
    so any "$ref" key anywhere in the schema document is Unsupported as an
    external-validator limitation, separate from schema semantics.
    """

    def any_ref(node):
        if isinstance(node, dict):
            return "$ref" in node or any(any_ref(v) for v in node.values())
        if isinstance(node, list):
            return any(any_ref(v) for v in node)
        return False

    has_ref = any_ref(value)
    has_float_bound = has_bound = has_multiple = has_exclusive = False

    def walk_schema(node):
        nonlocal has_float_bound, has_bound, has_multiple, has_exclusive
        if isinstance(node, bool) or not isinstance(node, dict):
            return
        for key, val in node.items():
            if key in BOUND_KEYS:
                has_bound = True
                if key in ("exclusiveMinimum", "exclusiveMaximum"):
                    has_exclusive = True
                if isinstance(val, float):
                    has_float_bound = True
            if key == "multipleOf":
                has_multiple = True
                if isinstance(val, float):
                    has_float_bound = True
            if key in SCHEMA_SINGLE_KEYS:
                walk_schema(val)
            elif key in SCHEMA_MAP_KEYS and isinstance(val, dict):
                for sub in val.values():
                    walk_schema(sub)
            elif key == "items":
                if isinstance(val, list):
                    for sub in val:
                        walk_schema(sub)
                else:
                    walk_schema(val)
            elif key in SCHEMA_ARRAY_KEYS and isinstance(val, list):
                for sub in val:
                    walk_schema(sub)

    walk_schema(value)
    return has_ref, has_float_bound, has_bound, has_multiple, has_exclusive


def _scan_tokens(text):
    """String-aware numeric token scan. Returns
    (int_out_of_i128, int_outside_u64_i64, has_float_form, band_or_underflow,
    int_at_least_2p53)."""
    int_oob = int_wide = has_float = band = big_int = False
    i, n = 0, len(text)
    in_str = False
    esc = False
    while i < n:
        c = text[i]
        if in_str:
            if esc:
                esc = False
            elif c == "\\":
                esc = True
            elif c == '"':
                in_str = False
            i += 1
            continue
        if c == '"':
            in_str = True
            i += 1
            continue
        starts = c.isdigit() or (c == "-" and i + 1 < n and text[i + 1].isdigit())
        if not starts:
            i += 1
            continue
        start = i
        if c == "-":
            i += 1
        while i < n and text[i].isdigit():
            i += 1
        is_float = False
        if i < n and text[i] == ".":
            is_float = True
            i += 1
            while i < n and text[i].isdigit():
                i += 1
        if i < n and text[i] in "eE":
            is_float = True
            i += 1
            if i < n and text[i] in "+-":
                i += 1
            while i < n and text[i].isdigit():
                i += 1
        token = text[start:i]
        if is_float:
            has_float = True
            c = _canon(token)
            if not c["zero"]:
                value = _f64(token)
                if c["overflow"] or value is None or value == 0.0 or _abs_ge_threshold(token, FLOAT_BAND_THRESHOLD):
                    band = True
        else:
            digits = token[1:] if token.startswith("-") else token
            if len(digits) > 39:
                int_oob = True
                continue
            value = _int_value(token)
            if value is None or value < I128_MIN or value > I128_MAX:
                int_oob = True
                continue
            if value > 2**64 - 1 or value < -(2**63):
                int_wide = True
            if value >= 2**53 or value <= -(2**53):
                big_int = True
    return int_oob, int_wide, has_float, band, big_int


def _has_numeric(schema):
    return isinstance(schema, dict) and any(k in NUMERIC_KEYS for k in schema)


def _nonconjunctive_numeric(schema):
    """True when a numeric bound/multipleOf sits outside the exact-guard
    traversal: a non-conjunctive applicator, patternProperties, or
    additionalProperties under a non-empty patternProperties."""

    def walk(value, conjunctive):
        if isinstance(value, dict):
            if not conjunctive and _has_numeric(value):
                return True
            items = value.get("items")
            for key, val in value.items():
                if key == "properties" and isinstance(val, dict):
                    if any(walk(sub, conjunctive) for sub in val.values()):
                        return True
                elif key == "items" and isinstance(val, dict):
                    if walk(val, conjunctive):
                        return True
                elif key == "items" and isinstance(val, list):
                    if any(walk(sub, conjunctive) for sub in val):
                        return True
                elif key == "additionalItems" and isinstance(val, dict):
                    # Draft 7 applies additionalItems only with an items tuple.
                    if isinstance(items, list) and walk(val, conjunctive):
                        return True
                elif key == "allOf" and isinstance(val, list):
                    if any(walk(sub, conjunctive) for sub in val):
                        return True
                elif key == "additionalProperties" and isinstance(val, dict):
                    patterns = value.get("patternProperties")
                    if isinstance(patterns, dict) and patterns:
                        # No ECMA-262 regex engine in the oracle: the affected
                        # domain is Unsupported in every lane.
                        if walk(val, False):
                            return True
                    elif walk(val, conjunctive):
                        return True
                elif key in ("anyOf", "oneOf") and isinstance(val, list):
                    if any(walk(sub, False) for sub in val):
                        return True
                elif key in ("not", "if", "then", "else", "contains") and isinstance(val, dict):
                    if walk(val, False):
                        return True
                elif key == "dependencies" and isinstance(val, dict):
                    for sub in val.values():
                        if isinstance(sub, dict) and walk(sub, False):
                            return True
                elif key == "patternProperties" and isinstance(val, dict):
                    if any(walk(sub, False) for sub in val.values()):
                        return True
        elif isinstance(value, list):
            if any(walk(item, conjunctive) for item in value):
                return True
        return False

    return walk(schema, True)


def _collect_equality(schema):
    consts, enums = [], []
    unique = type_integer = False

    def walk_schema(node):
        nonlocal unique, type_integer
        if isinstance(node, bool) or not isinstance(node, dict):
            return
        for key, val in node.items():
            if key == "const":
                if isinstance(val, Num):
                    consts.append(("scalar", [str(val)]))
                elif isinstance(val, (dict, list)):
                    consts.append(("container", list(_nums(val))))
                continue
            elif key == "enum" and isinstance(val, list):
                enums.append(list(_nums(val)))
                continue
            elif key == "uniqueItems" and val is True:
                unique = True
            elif key == "type":
                if val == "integer" or (isinstance(val, list) and "integer" in val):
                    type_integer = True
            # Recurse only into actual subschema positions. Literal values
            # (const/enum/default/examples), propertyNames (which applies to
            # key strings, not instance numbers), definitions, and unknown
            # keywords are not numeric-equality schema positions.
            if key in SCHEMA_SINGLE_KEYS and key != "propertyNames":
                walk_schema(val)
            elif key in SCHEMA_MAP_KEYS and isinstance(val, dict):
                for sub in val.values():
                    walk_schema(sub)
            elif key == "items":
                if isinstance(val, list):
                    for sub in val:
                        walk_schema(sub)
                else:
                    walk_schema(val)
            elif key in SCHEMA_ARRAY_KEYS and isinstance(val, list):
                for sub in val:
                    walk_schema(sub)

    walk_schema(schema)
    return consts, enums, unique, type_integer


def _equality_unsupported(schema_n, instance_n):
    """Compare the exact decimal result with the simulated Python and Rust
    comparators for every number pair an equality keyword could compare."""
    consts, enums, unique, type_integer = _collect_equality(schema_n)
    # Deduplicate raw tokens before pairwise simulation: identical tokens
    # have identical comparator outcomes, so repeats add no information.
    instance_tokens = sorted(set(_nums(instance_n)))
    for kind, values in consts:
        for a in sorted(set(values)):
            for b in instance_tokens:
                if _unsafe_pair(a, b, kind):
                    return True
    for values in enums:
        for a in sorted(set(values)):
            for b in instance_tokens:
                if _unsafe_pair(a, b, "container"):
                    return True
    if unique:
        for index, a in enumerate(instance_tokens):
            for b in instance_tokens[index + 1:]:
                if _unsafe_pair(a, b, "container"):
                    return True
        if _unique_hash_unsupported(instance_n):
            return True
    if type_integer:
        for token in instance_tokens:
            if not _is_float_form(token):
                continue
            c = _canon(token)
            exact_integer = c["zero"] or c["e10"] >= 0
            value = _f64(token)
            if value is None:
                return True
            if exact_integer != value.is_integer():
                return True
    return False


def _multiple_of_violated(schema, inst_dec):
    """True when a conjunctive multipleOf constraint (root,
    properties/items tuple/additionalItems/additionalProperties without
    patterns/allOf) is violated under exact arithmetic parsed from the raw
    JSON tokens (Decimal-parsed schema and instance, Fraction quotient).
    Non-conjunctive positions are Unsupported before this runs."""
    if not isinstance(schema, dict):
        return False
    mo = schema.get("multipleOf")
    if isinstance(mo, (int, float, Decimal)) and not isinstance(mo, bool) and isinstance(inst_dec, Decimal):
        # Exact rational arithmetic: Decimal division rounds at context
        # precision (28 digits) and would wrongly accept huge quotients;
        # Fraction(Decimal) is exact.
        q = Fraction(inst_dec) / Fraction(mo if isinstance(mo, Decimal) else Decimal(str(mo)))
        if q.denominator != 1:
            return True
    props = schema.get("properties")
    if isinstance(props, dict) and isinstance(inst_dec, dict):
        for key, sub in props.items():
            if key in inst_dec and _multiple_of_violated(sub, inst_dec[key]):
                return True
    items = schema.get("items")
    if isinstance(items, dict) and isinstance(inst_dec, list):
        if any(_multiple_of_violated(items, v) for v in inst_dec):
            return True
    elif isinstance(items, list) and isinstance(inst_dec, list):
        if any(_multiple_of_violated(sub, v) for sub, v in zip(items, inst_dec)):
            return True
        addl_items = schema.get("additionalItems")
        if isinstance(addl_items, dict):
            if any(_multiple_of_violated(addl_items, v) for v in inst_dec[len(items):]):
                return True
    addl = schema.get("additionalProperties")
    patterns = schema.get("patternProperties")
    if isinstance(addl, dict) and isinstance(inst_dec, dict) and not (isinstance(patterns, dict) and patterns):
        known = set(props) if isinstance(props, dict) else set()
        if any(_multiple_of_violated(addl, v) for k, v in inst_dec.items() if k not in known):
            return True
    allof = schema.get("allOf")
    if isinstance(allof, list):
        if any(_multiple_of_violated(sub, inst_dec) for sub in allof):
            return True
    return False


def _strip_conjunctive_multiple_of(schema):
    if not isinstance(schema, dict):
        return schema
    out = {k: v for k, v in schema.items() if k != "multipleOf"}
    if isinstance(out.get("properties"), dict):
        out["properties"] = {k: _strip_conjunctive_multiple_of(v) for k, v in out["properties"].items()}
    if isinstance(out.get("items"), dict):
        out["items"] = _strip_conjunctive_multiple_of(out["items"])
    elif isinstance(out.get("items"), list):
        out["items"] = [_strip_conjunctive_multiple_of(v) for v in out["items"]]
        if isinstance(out.get("additionalItems"), dict):
            out["additionalItems"] = _strip_conjunctive_multiple_of(out["additionalItems"])
    patterns = out.get("patternProperties")
    if isinstance(out.get("additionalProperties"), dict) and not (isinstance(patterns, dict) and patterns):
        out["additionalProperties"] = _strip_conjunctive_multiple_of(out["additionalProperties"])
    if isinstance(out.get("allOf"), list):
        out["allOf"] = [_strip_conjunctive_multiple_of(v) for v in out["allOf"]]
    return out


UNSUPPORTED = object()

BOUND_KEYS = {"minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum"}
NUMERIC_KEYS = BOUND_KEYS | {"multipleOf"}
I128_MIN = -(2**127)
I128_MAX = 2**127 - 1
FLOAT_BAND_THRESHOLD = "170141183460469193952755440758722396160"


def _unsupported(case):
    """Stage 1.6 policy, identical in every lane. A case is outside the
    exact domain when:
    - the schema has a "$ref" key (including escaped spellings) or a
      float-form bound/multipleOf value;
    - a numeric bound/multipleOf sits outside the conjunctive exact guards;
    - a numeric token outside strings is an integer outside i128, a nonzero
      float that is non-finite, underflows f64 to zero, or reaches the f64
      ulp band below 2^127;
    - an exclusive bound combines with an integer outside u64/i64 (Rust
      numeric.rs falls back to f64 and a satisfied strict bound can flip);
    - an integer multipleOf has a >=2^53 instance, or a bound/multipleOf
      combines with a float-form instance token;
    - a const/enum/uniqueItems/type:integer number pair makes the exact
      decimal result disagree with the simulated Python or Rust comparator.
    """
    try:
        schema = json.loads(case["schema_json"])
    except Exception:
        return True
    has_ref, has_float_bound, has_bound, has_multiple, has_exclusive = _walk_keys(schema)
    if has_ref or has_float_bound:
        return True
    if _nonconjunctive_numeric(schema):
        return True
    s_int, s_wide, _s_float, s_band, _s_big = _scan_tokens(case["schema_json"])
    i_int, i_wide, i_float, i_band, i_big = _scan_tokens(case["instance_json"])
    if has_exclusive and (s_wide or i_wide):
        return True
    if s_int or i_int or s_band or i_band:
        return True
    if has_multiple and i_big:
        return True
    if (has_bound or has_multiple) and i_float:
        return True
    try:
        schema_n = json.loads(case["schema_json"], parse_float=Num, parse_int=Num)
        instance_n = json.loads(case["instance_json"], parse_float=Num, parse_int=Num)
    except Exception:
        return True
    return _equality_unsupported(schema_n, instance_n)


def _decimal(token):
    """Decimal parse that only special-cases the exactly-zero huge exponent
    (0e<huge>), which is decidable and outside Decimal's context range."""
    try:
        return Decimal(token)
    except InvalidOperation:
        if _canon(token)["zero"]:
            return Decimal(0)
        raise


def python_reference(case):
    if _unsupported(case):
        return UNSUPPORTED
    schema = json.loads(case["schema_json"])
    instance = json.loads(case["instance_json"])
    Draft7Validator.check_schema(schema)
    dec_instance = json.loads(case["instance_json"], parse_float=_decimal, parse_int=Decimal)
    dec_schema = json.loads(case["schema_json"], parse_float=_decimal, parse_int=Decimal)
    if _multiple_of_violated(dec_schema, dec_instance):
        return False
    rest = _strip_conjunctive_multiple_of(schema)
    return Draft7Validator(rest, registry=Registry()).is_valid(instance)


def python_compiled(case):
    if _unsupported(case):
        return UNSUPPORTED
    schema = json.loads(case["schema_json"])
    instance = json.loads(case["instance_json"])
    # No default insertion or format checking; corpus schemas are Draft 7.
    validate = fastjsonschema.compile(schema, use_default=False, use_formats=False)
    try:
        validate(instance)
    except fastjsonschema.JsonSchemaValueException:
        return False
    return True


def rust_reference(case, binary):
    result = subprocess.run(
        [str(binary.resolve())],
        input=case["schema_json"] + "\n" + case["instance_json"] + "\n",
        text=True, capture_output=True, timeout=15, check=True,
    )
    if result.stdout.strip() == "unsupported":
        return UNSUPPORTED
    value = json.loads(result.stdout)
    if type(value) is not bool:
        raise ValueError("Rust lane must return a JSON boolean")
    return value


def _load_corpus(raw):
    cases = json.loads(raw)
    ids = set()
    for case in cases:
        cid = case["id"]
        if cid in ids:
            raise SystemExit(f"duplicate corpus id: {cid}")
        ids.add(cid)
        schema = json.loads(case["schema_json"])
        declared = schema.get("$schema") if isinstance(schema, dict) else None
        if declared is not None and declared != DRAFT7_URI:
            raise SystemExit(f"{cid}: only Draft 7 is accepted, got {declared!r}")
        expected = case["expected"]
        if not (type(expected) is bool or expected == "unsupported"):
            raise SystemExit(f"{cid}: expected must be a boolean or 'unsupported'")
        if type(case.get("draft7_expected")) is not bool:
            raise SystemExit(f"{cid}: draft7_expected must be a boolean")
        if type(expected) is bool and expected != case["draft7_expected"]:
            raise SystemExit(f"{cid}: decidable expected must equal draft7_expected")
    return cases


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rust-bin", type=Path)
    parser.add_argument("--python-only", action="store_true", help="partial research run; never a full gate")
    parser.add_argument("--report", required=True, type=Path)
    args = parser.parse_args()
    if args.python_only == bool(args.rust_bin):
        parser.error("choose exactly one: --rust-bin PATH or --python-only")
    # Fixed trusted corpus, never accept arbitrary external schema paths.
    raw = CORPUS.read_bytes()
    corpus_sha256 = hashlib.sha256(raw).hexdigest()
    cases = _load_corpus(raw)
    lanes = {"python-jsonschema": python_reference, "fastjsonschema": python_compiled}
    if args.rust_bin:
        lanes["rust-jsonschema"] = lambda case: rust_reference(case, args.rust_bin)
    report = {
        "scope": "synthetic Draft 7; not Telegram or proof evidence",
        "corpus_sha256": corpus_sha256,
        "python": platform.python_version(),
        "packages": {n: metadata.version(n) for n in (
            "jsonschema", "fastjsonschema", "attrs", "referencing", "rpds-py", "jsonschema-specifications"
        )},
        "rust": {"state": "executed" if args.rust_bin else "not-run", "binary_sha256": None},
        "cases": [],
    }
    if args.rust_bin:
        report["rust"]["binary_sha256"] = hashlib.sha256(args.rust_bin.read_bytes()).hexdigest()
    mismatch_cases = error_cases = incomplete_cases = executed_cases = 0
    decidable = unsupported = official_known = semantic_coverage = ref_cases = 0
    boolean_lane_verdicts = unsupported_lane_verdicts = error_lane_verdicts = 0
    support_violation_cases = 0
    for case in cases:
        support = "unsupported" if case["expected"] == "unsupported" else "decidable"
        expected = case["draft7_expected"]
        has_ref = _walk_keys(json.loads(case["schema_json"]))[0]
        row = {"id": case["id"], "support": support, "draft7_expected": expected,
               "semantic_coverage": support == "decidable" and not has_ref, "results": {}}
        for name, lane in lanes.items():
            try:
                value = lane(case)
                if value is UNSUPPORTED:
                    row["results"][name] = {"unsupported": True}
                elif type(value) is not bool:
                    raise ValueError("lane must return bool or unsupported")
                else:
                    row["results"][name] = {"valid": value}
            except Exception as exc:
                row["results"][name] = {"error": type(exc).__name__, "detail": str(exc)}
        values = [r["valid"] for r in row["results"].values() if "valid" in r]
        n_bool = len(values)
        n_unsupported = sum(1 for r in row["results"].values() if r.get("unsupported"))
        n_error = sum(1 for r in row["results"].values() if "error" in r)
        row["boolean_lanes"] = n_bool
        row["unsupported_lanes"] = n_unsupported
        row["error_lanes"] = n_error
        row["executed_lanes"] = n_bool + n_unsupported
        row["disagreement"] = len(set(values)) > 1
        row["support_violation"] = (
            (support == "decidable" and n_unsupported > 0)
            or (support == "unsupported" and n_bool > 0)
        )
        row["golden_mismatch"] = support == "decidable" and any(v != expected for v in values)
        row["executed"] = support == "decidable" and n_bool == len(lanes)
        row["incomplete"] = not (
            (support == "decidable" and n_bool == len(lanes))
            or (support == "unsupported" and n_unsupported == len(lanes))
        )
        row["error"] = n_error > 0
        # Semantic coverage means successfully executed coverage: a decidable,
        # $ref-free row counts only when every lane produced the correct
        # boolean without error. Decidable-but-failed rows stay visible in
        # executed/mismatch/error denominators, not here.
        row["semantic_coverage"] = (
            support == "decidable"
            and not has_ref
            and row["executed"]
            and not row["golden_mismatch"]
            and not row["error"]
        )
        decidable += support == "decidable"
        unsupported += support == "unsupported"
        official_known += type(expected) is bool
        ref_cases += has_ref
        semantic_coverage += row["semantic_coverage"]
        executed_cases += row["executed"]
        boolean_lane_verdicts += n_bool
        unsupported_lane_verdicts += n_unsupported
        error_lane_verdicts += n_error
        mismatch_cases += int(row["disagreement"] or row["golden_mismatch"])
        support_violation_cases += int(row["support_violation"])
        error_cases += int(row["error"])
        incomplete_cases += int(row["incomplete"])
        report["cases"].append(row)
    # Fail closed on a vacuous denominator: an empty corpus, an
    # Unsupported-only corpus, or a corpus with no executed semantic cases
    # must never be a successful full gate.
    vacuous_gate = (
        len(cases) == 0
        or decidable == 0
        or executed_cases == 0
        or semantic_coverage == 0
    )
    baseline_regression = not (
        corpus_sha256 == BASELINE_CORPUS_SHA256
        and len(cases) == BASELINE_CASES
        and decidable == BASELINE_DECIDABLE
        and unsupported == BASELINE_UNSUPPORTED
        and official_known == BASELINE_OFFICIAL_KNOWN
        and semantic_coverage >= BASELINE_MIN_SEMANTIC_COVERAGE
    )
    report["summary"] = {
        "cases": len(cases),
        "lanes": len(lanes),
        "lane_runs": len(cases) * len(lanes),
        "decidable": decidable,
        "unsupported": unsupported,
        "official_known": official_known,
        "boolean_lane_verdicts": boolean_lane_verdicts,
        "unsupported_lane_verdicts": unsupported_lane_verdicts,
        "error_lane_verdicts": error_lane_verdicts,
        "executed_lanes": boolean_lane_verdicts + unsupported_lane_verdicts,
        "executed_cases": executed_cases,
        "semantic_coverage": semantic_coverage,
        "ref_cases": ref_cases,
        "mismatching_cases": mismatch_cases,
        "support_violation_cases": support_violation_cases,
        "error_cases": error_cases,
        "incomplete_cases": incomplete_cases,
        "full_gate": not args.python_only,
        "vacuous_gate": vacuous_gate,
        "baseline": {
            "cases": BASELINE_CASES,
            "decidable": BASELINE_DECIDABLE,
            "unsupported": BASELINE_UNSUPPORTED,
            "official_known": BASELINE_OFFICIAL_KNOWN,
            "min_semantic_coverage": BASELINE_MIN_SEMANTIC_COVERAGE,
            "corpus_sha256": BASELINE_CORPUS_SHA256,
        },
        "baseline_regression": baseline_regression,
    }
    args.report.parent.mkdir(parents=True, exist_ok=True)
    args.report.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(json.dumps(report["summary"], sort_keys=True))
    # 0 is full success only; 1 semantic mismatch; 3 execution failure,
    # support-policy violation, vacuous full gate, or baseline regression;
    # 4 partial research run.
    if error_cases or incomplete_cases or support_violation_cases:
        return 3
    if baseline_regression:
        return 3
    if mismatch_cases:
        return 1
    if args.python_only:
        return 4
    return 3 if vacuous_gate else 0


if __name__ == "__main__":
    sys.exit(main())
