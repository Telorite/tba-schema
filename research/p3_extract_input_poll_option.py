#!/usr/bin/env python3
"""Extract the InputPollOption profile from teloxide's
`types/input_poll_option.rs`: struct + formatting enum +
media() setter doc + reject_media error message.

Usage:
  python3 research/p3_extract_input_poll_option.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/input_poll_option.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-input-poll-option-profile.json'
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

def find_block(pattern):
    m = re.search(pattern, prod)
    assert m, f'not found: {pattern}'
    start = prod[:m.start()].count('\n')
    _, body = brace_slice(start)
    return m, start, body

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

def official_of(doc_lines):
    for d in doc_lines:
        s = d.strip()[3:].strip()
        if s.startswith('[The official docs]('):
            return s[s.index('(')+1:s.rindex(')')].rstrip('.')
    return ''

m, start, body = find_block(r'(?m)^pub struct InputPollOption \{')
fields, order = parse_fields(body)
profile['official_link'] = official_of(doc_above(start))
profile['struct_doc'] = clean_doc(doc_above(start))
profile['struct_attrs'] = attrs_above(start)
profile['fields'] = fields
profile['field_order'] = order

m, start, body = find_block(r'(?m)^pub enum InputPollOptionFormatting \{')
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
profile['formatting_enum'] = {'doc': clean_doc(doc_above(start)),
                              'attrs': attrs_above(start),
                              'variants': variants}

# media() setter doc
mm = re.search(r'(?m)^    pub fn media\(mut self', prod)
assert mm
mstart = prod[:mm.start()].count('\n')
profile['media_setter_doc'] = clean_doc(doc_above(mstart))

# reject_media error message
em = re.search(r'Error::custom\("((?:[^"\\]|\\.)*)"\)', prod)
assert em
profile['reject_media_message'] = em.group(1)

Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print('fields:', order)
print('variants:', [(v['variant'], v['payload']) for v in variants])
print('reject:', profile['reject_media_message'])
