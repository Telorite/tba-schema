#!/usr/bin/env python3
"""Extract the InaccessibleMessage profile from teloxide's
`types/inaccessible_message.rs`: struct fields/docs/attrs, wire
struct doc/fields, and the Serialize impl doc line.

Usage:
  python3 research/p3_extract_inaccessible.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/inaccessible_message.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-inaccessible-profile.json'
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
    in_str = False
    esc = False
    for i in range(start_idx, len(lines)):
        line = lines[i]
        j = 0
        while j < len(line):
            ch = line[j]
            nxt = line[j+1] if j + 1 < len(line) else ''
            if in_str:
                if esc:
                    esc = False
                elif ch == '\\':
                    esc = True
                elif ch == '"':
                    in_str = False
                j += 1
                continue
            if ch == '/' and nxt == '/':
                break
            if ch == '"':
                in_str = True
            elif ch == '{':
                depth += 1
                started = True
            elif ch == '}':
                depth -= 1
                if started and depth == 0:
                    return i + 1, lines[start_idx:i+1]
            j += 1
    return len(lines), lines[start_idx:]

def parse_fields(body_lines, pub_only=True):
    fields = {}
    order = []
    pending_doc, pending_attrs = [], []
    field_re = re.compile(r'^\s*(?:pub\s+)?(\w+)\s*:') if not pub_only else re.compile(r'^\s*pub\s+(\w+)\s*:')
    for line in body_lines:
        s = line.strip()
        fm = field_re.match(line)
        if fm and not s.startswith('#['):
            fname = fm.group(1)
            if fname in ('pub', 'struct'):
                continue
            rest = line[fm.end():]
            if '//' in rest:
                rest = rest.split('//')[0]
            entry = {'type': re.sub(r'\s+', ' ', rest).strip().rstrip(',')}
            if pending_doc:
                entry['doc'] = '\n'.join(pending_doc)
            if pending_attrs:
                entry['attrs'] = list(pending_attrs)
            fields[fname] = entry
            order.append(fname)
            pending_doc, pending_attrs = [], []
            continue
        if s.startswith('///'):
            pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
        elif s.startswith('#['):
            pending_attrs.append(s)
        elif s == '':
            pending_doc, pending_attrs = [], []
    return fields, order

profile = {}
header = []
header_blank_after = []
for line in prod.split('\n'):
    if line.startswith('///'):
        break
    if line == '' and header:
        header_blank_after.append(len(header) - 1)
        continue
    if line.startswith('use '):
        header.append(line.rstrip())
profile['header_uses'] = header
profile['header_blank_after'] = header_blank_after

m = re.search(r'(?m)^pub struct InaccessibleMessage \{', prod)
assert m
start = prod[:m.start()].count('\n')
_, body = brace_slice(start)
fields, order = parse_fields(body)
profile['struct_doc'] = clean_doc(doc_above(start))
profile['struct_attrs'] = attrs_above(start)
profile['fields'] = fields
profile['field_order'] = order

m = re.search(r"(?m)^struct InaccessibleMessageWire<'a> \{", prod)
assert m
start = prod[:m.start()].count('\n')
_, body = brace_slice(start)
wfields, worder = parse_fields(body, pub_only=False)
profile['wire_doc'] = clean_doc(doc_above(start))
profile['wire_attrs'] = attrs_above(start)
profile['wire_fields'] = wfields
profile['wire_field_order'] = worder

# Serialize impl doc is above the struct (wire doc); capture const path
cm = re.search(r'date: ([\w:]+)::(\w+),', prod)
assert cm
profile['date_const_path'] = cm.group(1)
profile['date_const_name'] = cm.group(2)

Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print('fields:', order, 'wire:', worder, 'const:', profile['date_const_path'], profile['date_const_name'])
