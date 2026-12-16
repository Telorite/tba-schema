import json, re, collections
from pathlib import Path

import sys
inv = json.load(open(sys.argv[1] if len(sys.argv) > 1 else 'research/p3-object-inventory.json'))
rows = [r for r in inv['diff_rows'] if r['category'] == 'discriminator-field-omitted']
TYPES = Path(sys.argv[2] if len(sys.argv) > 2 else 'crates/teloxide-core/src/types')
doc = json.load(open(sys.argv[3] if len(sys.argv) > 3 else 'research/p0/cpp/documented-ir.json'))
doc_objs = {o['name']: o for o in doc['objects']}

def type_slice(name):
    for p in sorted(TYPES.rglob('*.rs')):
        text = p.read_text(encoding='utf-8', errors='ignore')
        m = re.search(r'pub struct ' + re.escape(name) + r'\b', text)
        if m:
            # slice to next top-level item (incl. macro invocations,
            # which otherwise bleed following types into the slice)
            nxt = re.search(r'(?m)^(?:pub (?:struct|enum|type|fn|impl|use|mod)\b|[a-z_]+\s*!\s*\{)', text[m.end():])
            end = m.end() + nxt.start() if nxt else len(text)
            return p, text[m.start():end]
    return None, None

stats = collections.Counter()
examples = collections.defaultdict(list)
for r in rows:
    name = r['type']
    p, sl = type_slice(name)
    obj = doc_objs.get(name)
    if obj is None:
        stats['no-ir-object'] += 1
        continue
    fields = obj['data'].get('fields') or []
    # teloxide struct field names (pub <name>:) excluding type/status tag field
    tel_fields = re.findall(r'(?m)^\s+pub (?:r#)?(\w+):', sl or '')
    # IR field kinds summary
    kinds = collections.Counter(f['type'].get('kind') for f in fields)
    has_or = any(f['type'].get('kind') == 'or' for f in fields)
    has_array_or = any(f['type'].get('kind') in ('or',) for f in fields)
    builder = 'impl ' + name in (sl or '')
    stats[f'fields={len(fields)}'] += 1
    if has_or: stats['has-or-field'] += 1
    if 'custom' in str(sl): pass
    examples[name] = {'file': str(p.relative_to(TYPES)) if p else None,
                     'ir_fields': [(f['name'], f['type'].get('kind'), f['required']) for f in fields],
                     'tel_fields': tel_fields}
    # type mapping samples for integer fields
    for f in fields:
        if f['type'].get('kind') == 'integer':
            m = re.search(r'pub (?:r#)?' + re.escape(f['name']) + r':\s*([^,\n]+)', sl or '')
            if m: examples[name].setdefault('int_map', {})[f['name']] = m.group(1).strip()
        if f['type'].get('kind') == 'string':
            m = re.search(r'pub (?:r#)?' + re.escape(f['name']) + r':\s*([^,\n]+)', sl or '')
            if m: examples[name].setdefault('str_map', {})[f['name']] = m.group(1).strip()

print('types:', len(rows))
print(stats.most_common(12))
# integer mapping census across these types
intmap = collections.Counter()
strmap = collections.Counter()
for name, ex in examples.items():
    for fname, ty in ex.get('int_map', {}).items(): intmap[(fname, ty)] += 1
    for fname, ty in ex.get('str_map', {}).items(): strmap[(fname, ty)] += 1
print('int field type mapping (field -> rust type):')
for k, v in sorted(intmap.items()): print(' ', v, k)
print('string field type mapping:')
for k, v in sorted(strmap.items()): print(' ', v, k)
Path(sys.argv[4] if len(sys.argv) > 4 else 'research/p3-field-mapping-census.json').write_text(json.dumps(examples, indent=1, sort_keys=True) + '\n')
print('wrote census')
for n in ['RichTextBold', 'InlineQueryResultPhoto', 'InputMediaPhoto', 'ChatMemberOwner']:
    print(n, json.dumps(examples.get(n), indent=1)[:900])
