#!/usr/bin/env python3
"""Extract the UniqueGiftInfo profile from teloxide's
`types/unique_gift_info.rs`: struct fields/docs/attrs and the
UniqueGiftOrigin enum (doc/attrs/variants).

Usage:
  python3 research/p3_extract_unique_gift.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/unique_gift_info.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-unique-gift-profile.json'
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

def parse_fields(body_lines):
    fields = {}
    order = []
    pending_doc, pending_attrs = [], []
    pending_blank = False
    field_re = re.compile(r'^\s*pub\s+(\w+)\s*:')
    for line in body_lines:
        s = line.strip()
        fm = field_re.match(line)
        if fm:
            fname = fm.group(1)
            rest = line[fm.end():]
            if '//' in rest:
                rest = rest.split('//')[0]
            assert rest.rstrip().endswith(','), f'multi-line type: {line!r}'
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
    return fields, order

def find_decl(pattern):
    m = re.search(pattern, prod)
    assert m, f'not found: {pattern}'
    start = prod[:m.start()].count('\n')
    _, body = brace_slice(start)
    return m, start, body

profile = {}
m, start, body = find_decl(r'(?m)^pub struct UniqueGiftInfo \{')
fields, order = parse_fields(body)
profile['struct'] = {'struct_doc': clean_doc(doc_above(start)),
                     'struct_attrs': attrs_above(start),
                     'fields': fields, 'field_order': order}

m, start, body = find_decl(r'(?m)^pub enum UniqueGiftOrigin \{')
variants = []
for line in body:
    vm = re.match(r'^\s*(\w+),?$', line)
    if vm and vm.group(1) not in ('pub',):
        variants.append(vm.group(1))
profile['origin_enum'] = {'name': 'UniqueGiftOrigin',
                          'doc': clean_doc(doc_above(start)),
                          'attrs': attrs_above(start),
                          'variants': variants}

header = []
for line in prod.split('\n'):
    if line.startswith('///'):
        break
    if line.startswith('use '):
        header.append(line.rstrip())
profile['header_uses'] = header

Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print('fields:', order)
print('origin variants:', variants)
print('header:', header)
