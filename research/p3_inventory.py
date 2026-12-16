import json, re, collections
from pathlib import Path

import sys
report = json.load(open(sys.argv[1] if len(sys.argv) > 1 else 'research/codegen-parity-report.json'))
diffs = report.get('field_diffs_shared_types', {})
fork_only = report.get('types_only_in_fork', [])
gen_only = report.get('types_only_in_generated', [])
TYPES = Path(sys.argv[2] if len(sys.argv) > 2 else 'crates/teloxide-core/src/types')

# Per-type definition slices: from `pub (struct|enum|type) Name` to next such def at col 0-ish.
index = {}
for p in sorted(TYPES.rglob('*.rs')):
    text = p.read_text(encoding='utf-8', errors='ignore')
    hits = [(m.start(), m.group(1)) for m in re.finditer(r'(?m)^pub (?:struct|enum|type) (\w+)', text)]
    for i, (pos, name) in enumerate(hits):
        end = hits[i+1][0] if i+1 < len(hits) else len(text)
        index.setdefault(name, (p, text[pos:end]))

def features(name):
    entry = index.get(name)
    if entry is None: return ['<no-file>']
    _, sl = entry
    out = []
    if '#[serde(flatten)]' in sl: out.append('flatten')
    if re.search(r'(serialize_with|deserialize_with)\s*=', sl): out.append('custom-serde-fn')
    if re.search(r'pub struct ' + re.escape(name) + r'\s*\(', sl): out.append('tuple-struct')
    if re.search(r'pub struct ' + re.escape(name) + r'\s*;', sl): out.append('unit-struct')
    if re.search(r'pub struct ' + re.escape(name) + r'\s*\{', sl): out.append('plain-struct')
    if re.search(r'pub enum ' + re.escape(name), sl): out.append('enum')
    if re.search(r'pub type ' + re.escape(name), sl): out.append('type-alias')
    if not out: out = ['other']
    return out

def classify(name, d):
    og = d.get('only_generated', []); ofk = d.get('only_fork', [])
    f = features(name)
    if og == ['type'] and not ofk:
        return 'discriminator-field-omitted'
    if 'flatten' in f: return 'flatten-kind'
    if 'enum' in f: return 'enum-shape'
    if 'tuple-struct' in f or 'unit-struct' in f or 'type-alias' in f: return 'wrapper-newtype'
    if 'custom-serde-fn' in f: return 'custom-serde'
    if 'plain-struct' in f: return 'plain-struct-field-diff'
    return 'other'

rows = []
cats = collections.Counter()
for name, d in sorted(diffs.items()):
    cat = classify(name, d)
    cats[cat] += 1
    rows.append({'type': name, 'category': cat, 'features': features(name),
                 'only_generated': d.get('only_generated', []), 'only_fork': d.get('only_fork', []),
                 'file': str(index[name][0].relative_to(TYPES)) if name in index else None})
print('103-diff categories:', dict(cats))
for r in rows:
    if r['category'] not in ('discriminator-field-omitted',):
        print(r['category'], r['type'], 'gen:', r['only_generated'][:3], 'fork:', r['only_fork'][:3])

fc = collections.Counter()
for name in fork_only:
    fc[tuple(features(name))] += 1
print('fork-only combos:', fc.most_common(8))
doc = json.load(open(sys.argv[3] if len(sys.argv) > 3 else 'research/p0/cpp/documented-ir.json'))
unsup = [o['name'] for o in doc['objects'] if o['data'].get('kind') == 'unknown']
print('unsupported:', unsup)
out = {
  'fork_commit': report.get('fork_commit'),
  'generated_from': 'scripts via research/p3_inventory.py (per-type slices of teloxide types/** at fork_commit)',
  'field_diff_categories': dict(cats),
  'diff_rows': rows,
  'fork_only_types': fork_only,
  'fork_only_feature_combos': {str(k): v for k, v in fc.most_common()},
  'generated_only_count': len(gen_only),
  'unsupported_objects': unsup,
}
Path(sys.argv[4] if len(sys.argv) > 4 else 'research/p3-object-inventory.json').write_text(json.dumps(out, indent=1, sort_keys=True) + '\n')
print('wrote inventory')
