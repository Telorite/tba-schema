#!/usr/bin/env python3
"""Extract the Poll profile from teloxide's `types/poll.rs`:
PollId newtype, Poll and PollOption structs (fields/docs/attrs in
source order), and the mentioned_users doc.

Usage:
  python3 research/p3_extract_poll.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/poll.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-poll-profile.json'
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

def brace_slice(start_idx):
    depth = 0
    started = False
    in_str = False
    esc = False
    block_comment = 0
    for i in range(start_idx, len(lines)):
        line = lines[i]
        j = 0
        while j < len(line):
            ch = line[j]
            nxt = line[j+1] if j + 1 < len(line) else ''
            if block_comment:
                if ch == '*' and nxt == '/':
                    block_comment -= 1
                    j += 2
                    continue
                j += 1
                continue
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
            if ch == '/' and nxt == '*':
                block_comment += 1
                j += 2
                continue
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

def official_of(doc_lines):
    for d in doc_lines:
        s = d.strip()[3:].strip()
        if s.startswith('[The official docs]('):
            return s[s.index('(')+1:s.rindex(')')].rstrip('.')
    return ''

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

def struct_entry(name):
    m = re.search(r'(?m)^pub struct ' + name + r' \{', prod)
    assert m, f'{name} not found'
    start = text[:m.start()].count('\n')
    _, body = brace_slice(start)
    docs = doc_above(start)
    fields, order = parse_fields(body)
    return {'official_link': official_of(docs),
            'struct_doc': clean_doc(docs),
            'struct_attrs': attrs_above(start),
            'fields': fields, 'field_order': order}

profile = {}
profile['poll_id'] = {}
m = re.search(r'(?m)^pub struct PollId\(pub (\w+)\);', prod)
assert m
start = prod[:m.start()].count('\n')
docs = doc_above(start)
profile['poll_id'] = {'inner_type': m.group(1),
                      'struct_doc': clean_doc(docs),
                      'struct_attrs': attrs_above(start)}
profile['poll'] = struct_entry('Poll')
profile['poll_option'] = struct_entry('PollOption')

# mentioned_users doc
mm = re.search(r'(?m)^    pub fn mentioned_users\(&self\)', prod)
assert mm
mstart = prod[:mm.start()].count('\n')
profile['mentioned_users_doc'] = clean_doc(doc_above(mstart))

# file header use lines (verbatim, before first doc)
header = []
for line in prod.split('\n'):
    if line.startswith('///'):
        break
    if line.startswith('use '):
        header.append(line.rstrip())
profile['header_uses'] = header

Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print('poll fields:', profile['poll']['field_order'])
print('option fields:', profile['poll_option']['field_order'])
print('header:', header)
