#!/usr/bin/env python3
"""Extract the KeyboardButtonPollType profile from teloxide's
hand-written `types/keyboard_button_poll_type.rs`: enum doc/attrs,
variants (doc/rename), the custom Deserialize `parse_tag` literals,
the unknown-variant list, and the visit_map fallback variant.

Usage:
  python3 research/p3_extract_poll_type.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/keyboard_button_poll_type.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-poll-type-profile.json'
text = Path(src_path).read_text(encoding='utf-8')
lines = text.split('\n')

def clean_doc(raw):
    docs = [l.strip()[3:][1:] if l.strip()[3:].startswith(' ') else l.strip()[3:] for l in raw]
    docs = [d for d in docs if not d.startswith('[The official docs](')]
    while docs and docs[-1] == '':
        docs.pop()
    return '\n'.join(docs)

def doc_above(idx):
    docs = []
    i = idx - 1
    while i >= 0:
        s = lines[i].strip()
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
    while i >= 0:
        s = lines[i].strip()
        if s.startswith('#['):
            out.append(s)
            i -= 1
            continue
        if s.startswith('///'):
            i -= 1
            continue
        break
    out.reverse()
    return out

def brace_slice(start_idx):
    depth = 0
    started = False
    for i in range(start_idx, len(lines)):
        for ch in lines[i]:
            if ch == '{':
                depth += 1
                started = True
            elif ch == '}':
                depth -= 1
                if started and depth == 0:
                    return i + 1, lines[start_idx:i+1]
    return len(lines), lines[start_idx:]

em = re.search(r'(?m)^pub enum (\w+) \{', text)
assert em, 'enum not found'
enum_name = em.group(1)
enum_line = text[:em.start()].count('\n')
end, body = brace_slice(enum_line)

variants = []
pending_doc, pending_attrs = [], []
for line in body:
    s = line.strip()
    if s.startswith('///'):
        pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
    elif s.startswith('#['):
        pending_attrs.append(s)
    elif s in ('', '{', '}') or s.startswith('pub enum '):
        pass
    else:
        vm = re.match(r'^(\w+),?$', s)
        assert vm, f'unrecognised enum body line (tuple/struct variant?): {s!r}'
        v = {'variant': vm.group(1)}
        if pending_doc:
            v['doc'] = '\n'.join(pending_doc)
        if pending_attrs:
            v['attrs'] = list(pending_attrs)
        variants.append(v)
        pending_doc, pending_attrs = [], []

# Production text only (before the trailing #[cfg(test)] module):
# tag/fallback patterns must never be scraped from tests.
prod_text = text.rsplit('\n#[cfg(test)]', 1)[0]

# parse_tag literals: "<lit>" => Some(Enum::Variant)
tag_literals = {}
for m in re.finditer(r'"((?:[^"\\]|\\.)*)"\s*=>\s*Some\(\w+::(\w+)\)', prod_text):
    assert m.group(2) not in tag_literals, f'duplicate parse_tag arm for {m.group(2)}'
    tag_literals[m.group(2)] = m.group(1)

# unknown-variant list in visit_seq error
um = re.search(r'unknown_variant\(&tag, &\[(.*?)\]\)', prod_text, re.S)
unknown_list = re.findall(r'"((?:[^"\\]|\\.)*)"', um.group(1)) if um else []

# visit_map fallback: unwrap_or(Self::Value::Any)
fm = re.search(r'unwrap_or\(Self::Value::(\w+)\)', prod_text)
fallback = fm.group(1) if fm else ''

docs = doc_above(enum_line)
profile = {
    'enum_name': enum_name,
    'enum_doc': clean_doc(docs),
    'enum_attrs': attrs_above(enum_line),
    'variants': variants,
    'tag_literals': tag_literals,
    'unknown_literals': unknown_list,
    'fallback_variant': fallback,
}
Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print(enum_name, 'variants:', [(v['variant'], v.get('attrs')) for v in variants])
print('tag_literals:', tag_literals)
print('unknown:', unknown_list, 'fallback:', fallback)
