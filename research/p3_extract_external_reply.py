#!/usr/bin/env python3
"""Extract the ExternalReplyInfo profile from teloxide's
`types/external_reply_info.rs`: struct fields and the
reply_content! invocation entries.

Usage:
  python3 research/p3_extract_external_reply.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/external_reply_info.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-external-reply-profile.json'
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

m = re.search(r'(?m)^pub struct ExternalReplyInfo \{', prod)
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
profile['struct'] = {'struct_doc': clean_doc(doc_above(start)),
                     'struct_attrs': attrs_above(start),
                     'fields': fields, 'field_order': order}

entries = []
for em in re.finditer(r'"(\w+)"\s*=>\s*(\w+)\((.+)\)', prod):
    entries.append({'key': em.group(1), 'variant': em.group(2), 'payload': em.group(3)})
profile['content_entries'] = entries

Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print('fields:', order)
print('entries:', len(entries), [(e['key'], e['variant']) for e in entries])
