#!/usr/bin/env python3
"""Extract the InlineKeyboardButton profile from teloxide's
`types/inline_keyboard_button.rs`.

Usage:
  python3 research/p3_extract_ik_button.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/inline_keyboard_button.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-ik-button-profile.json'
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

def official_of(doc_lines):
    for d in doc_lines:
        s = d.strip()[3:].strip()
        if s.startswith('[The official docs]('):
            return s[s.index('(')+1:s.rindex(')')].rstrip('.')
    return ''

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

profile = {}
header = []
header_blank_after = []
_hlines = prod.split('\n')
_hi = 0
while _hi < len(_hlines):
    line = _hlines[_hi]
    if line.startswith('///'):
        break
    if line == '' and header:
        header_blank_after.append(len(header) - 1)
        _hi += 1
        continue
    if line.startswith('use '):
        chunk = [line.rstrip()]
        while not chunk[-1].rstrip().endswith(';') and _hi + 1 < len(_hlines):
            _hi += 1
            chunk.append(_hlines[_hi].rstrip())
        header.append('\n'.join(chunk))
    _hi += 1
profile['header_uses'] = header
profile['header_blank_after'] = header_blank_after

m = re.search(r'(?m)^pub struct InlineKeyboardButton \{', prod)
assert m
start = prod[:m.start()].count('\n')
_, body = brace_slice(start)
fields = {}
order = []
pending_doc, pending_attrs = [], []
pending_blank = False
field_re = re.compile(r'^\s*pub\s+(\w+)\s*:')
for line in body:
    s = line.strip()
    fm = field_re.match(line)
    if fm:
        fname = fm.group(1)
        rest = line[fm.end():]
        if '//' in rest:
            rest = rest.split('//')[0]
        entry = {'type': re.sub(r'\s+', ' ', rest).strip().rstrip(','),
                 'blank_before': pending_blank and bool(fields)}
        if pending_doc:
            entry['doc'] = '\n'.join(pending_doc)
        if pending_attrs:
            entry['attrs'] = list(pending_attrs)
        fields[fname] = entry
        order.append(fname)
        pending_doc, pending_attrs = [], []
        pending_blank = False
        continue
    if s.startswith('///'):
        pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
    elif s.startswith('#['):
        pending_attrs.append(s)
    elif s == '':
        pending_blank = True
        pending_doc, pending_attrs = [], []
docs = doc_above(start)
profile['struct'] = {'struct_doc': clean_doc(docs),
                     'official_link': official_of(docs),
                     'struct_attrs': attrs_above(start),
                     'fields': fields, 'field_order': order}

m = re.search(r'(?m)^pub enum InlineKeyboardButtonKind \{', prod)
assert m
start = prod[:m.start()].count('\n')
_, body = brace_slice(start)
variants = []
pending_doc = []
for line in body:
    s = line.strip()
    if s.startswith('///'):
        pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
        continue
    vm = re.match(r'^(\w+)\((.+)\),?$', s)
    if vm:
        v = {'variant': vm.group(1), 'payload': vm.group(2)}
        if pending_doc:
            v['doc'] = '\n'.join(pending_doc)
        variants.append(v)
        pending_doc = []
    elif s == '':
        pending_doc = []
profile['kind_enum'] = {'attrs': attrs_above(start), 'variants': variants}

# impl method docs in order
impl_docs = {}
start = text[:re.search(r'(?m)^impl InlineKeyboardButton \{', prod).start()].count('\n')
_, ibody = brace_slice(start)
pending = []
order_docs = []
for line in ibody:
    s = line.strip()
    if s.startswith('///'):
        pending.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
        continue
    fm = re.match(r'pub fn (\w+)', s)
    if fm:
        impl_docs[fm.group(1)] = '\n'.join(pending)
        order_docs.append(fm.group(1))
        pending = []
    elif s == '':
        pending = []
profile['method_docs'] = impl_docs
profile['method_order'] = order_docs

Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print('fields:', order)
print('variants:', [(v['variant'], v['payload']) for v in variants])
print('methods:', order_docs)
