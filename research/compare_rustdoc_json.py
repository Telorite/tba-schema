import json, sys

def load(p):
    return json.load(open(p))

def surface(doc):
    idx = doc["index"]
    items = {}
    for id_str, path in (doc.get("paths") or {}).items():
        item = idx.get(id_str)
        if item is None or item.get("name") is None:
            continue
        kind = next(iter(item["inner"].keys()))
        items[(tuple(path), kind, item["name"])] = item
    return items, idx

def render_type(t, idx, depth=0):
    if depth > 4 or not isinstance(t, dict):
        return "?"
    if "primitive" in t:
        return t["primitive"]
    if "resolved_path" in t:
        rp = t["resolved_path"]
        return "::".join(rp.get("path") or [rp.get("name", "?")])
    if "generic" in t:
        return t["generic"]
    if "tuple" in t:
        return "(" + ",".join(render_type(x, idx, depth + 1) for x in t["tuple"]) + ")"
    return next(iter(t.keys()), "?")

def detail(item, idx):
    kind = next(iter(item["inner"].keys()))
    body = item["inner"][kind]
    if kind == "struct":
        fields = []
        for fid in body.get("fields") or []:
            f = idx.get(str(fid), {})
            fname = f.get("name", "?")
            finner = f.get("inner", {})
            if "struct_field" in finner:
                fields.append((fname, render_type(finner["struct_field"], idx)))
        return tuple(sorted(fields))
    if kind == "enum":
        return tuple(sorted(
            idx.get(str(v), {}).get("name") or "?" for v in body.get("variants") or []
        ))
    if kind == "union":
        return tuple(sorted(idx.get(str(f), {}).get("name") or "?" for f in body.get("fields") or []))
    return ()

gen = load(sys.argv[1]); base = load(sys.argv[2])
gi, gidx = surface(gen); bi, bidx = surface(base)
gset, bset = set(gi), set(bi)
only_gen, only_base = sorted(gset - bset), sorted(bset - gset)
print(f"public items (rustdoc paths): generated={len(gset)} baseline={len(bset)}")
print(f"only in generated: {len(only_gen)}")
for x in only_gen[:20]: print("  +", x)
print(f"only in baseline: {len(only_base)}")
for x in only_base[:20]: print("  -", x)
diffs = 0
for key in sorted(gset & bset):
    if detail(gi[key], gidx) != detail(bi[key], bidx):
        diffs += 1
        if diffs <= 15:
            print("DETAIL DIFF", key)
            print("  gen :", detail(gi[key], gidx)[:8])
            print("  base:", detail(bi[key], bidx)[:8])
print("struct-field/enum-variant detail diffs:", diffs)
sys.exit(1 if (only_gen or only_base or diffs) else 0)
