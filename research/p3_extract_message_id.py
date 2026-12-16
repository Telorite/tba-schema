#!/usr/bin/env python3
"""Extract the MessageId profile from teloxide's
`types/message_id.rs`: doc/attrs of the newtype, inner type,
raw struct name/field, and the N.B. comment block.

Usage:
  python3 research/p3_extract_message_id.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/message_id.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-message-id-profile.json'
text = Path(src_path).read_text(encoding='utf-8')
lines = text.split('\n')
prod = text.rsplit('\n#[cfg(test)]', 1)[0]

def clean_doc(raw):
    docs = [l.strip()[3:][1:] if l.strip()[3:].startswith(' ') else l.strip()[3:] for l in raw]
    docs = [d for d in docs if not d.startswith('[The official docs](')]
    while docs and docs[-1] == '':
        docs.pop()
    return '\n'.join(docs)

def doc_above(idx):
    docs = []
    i = idx - 1
    in_derive = False
    while i >= 0:
        s = lines[i].strip()
        if in_derive:
            if s.startswith('#[derive('):
                in_derive = False
            i -= 1
            continue
        if s == ')]':
            in_derive = True
            i -= 1
            continue
        if s.startswith('#['):
            i -= 1
            continue
        if s.startswith('///'):
            docs.append(lines[i])
            i -= 1
            continue
        break
    docs.reverse()
    return docs

def attrs_above(idx):
    out = []
    i = idx - 1
    in_derive = False
    while i >= 0:
        s = lines[i].strip()
        if in_derive:
            out.append(lines[i].rstrip())
            if s.startswith('#[derive('):
                in_derive = False
            i -= 1
            continue
        if s == ')]':
            in_derive = True
            out.append(lines[i].rstrip())
            i -= 1
            continue
        if s.startswith('#['):
            out.append(s)
            i -= 1
            continue
        if s.startswith('///'):
            i -= 1
            continue
        break
    out.reverse()
    joined = []
    buf = None
    for item in out:
        if buf is not None:
            buf.append(item)
            if item.strip() == ')]':
                joined.append('\n'.join(buf))
                buf = None
            continue
        if item.strip().startswith('#[derive(') and not item.strip().endswith(')]'):
            buf = [item]
            continue
        joined.append(item)
    if buf is not None:
        joined.append('\n'.join(buf))
    return joined

m = re.search(r'(?m)^pub struct (\w+)\(pub (\w+)\);', prod)
assert m, 'newtype not found'
name, inner = m.group(1), m.group(2)
start = prod[:m.start()].count('\n')
attrs = attrs_above(start)
serde_attr = next((a for a in attrs if 'serde(from' in a), '')
assert serde_attr, 'serde(from=) attr missing'
raw_m = re.search(r'from\s*=\s*"(\w+)"', serde_attr)
assert raw_m
raw_name = raw_m.group(1)
assert f'into = "{raw_name}"' in serde_attr.replace(' ', ' ') or f'into="{raw_name}"' in serde_attr.replace(' ', '')

# NB comment block between newtype and raw struct (preserve
# inner indentation: strip at most one space after //)
nb_lines = []
for line in prod.split('\n'):
    if line.startswith('// N.B.'):
        nb_lines.append(line[3:] if line[2:3] == ' ' else line[2:])
        continue
    if nb_lines and line.startswith('//'):
        nb_lines.append(line[3:] if line[2:3] == ' ' else line[2:])
    elif nb_lines:
        break

# raw struct field
rm = re.search(r'struct ' + raw_name + r' \{\s*(\w+): (\w+),?\s*\}', prod)
assert rm, 'raw struct field not found'
field_name, field_ty = rm.group(1), rm.group(2)

profile = {
    'name': name,
    'inner_type': inner,
    'struct_doc': clean_doc(doc_above(start)),
    'struct_attrs': attrs,
    'raw_name': raw_name,
    'raw_field': field_name,
    'raw_field_type': field_ty,
    'nb_comment': '\n'.join(nb_lines),
}
Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print(name, inner, raw_name, field_name, field_ty)
print('attrs:', len(attrs), 'nb lines:', len(nb_lines))
