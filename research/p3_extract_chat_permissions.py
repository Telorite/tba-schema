#!/usr/bin/env python3
"""Extract the ChatPermissions profile from teloxide's
`types/chat_permissions.rs`: bitflags consts (doc/value), can_*
getter mapping, and Raw helper fields.

Usage:
  python3 research/p3_extract_chat_permissions.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/chat_permissions.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-chat-permissions-profile.json'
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
for line in prod.split('\n'):
    if line.startswith('bitflags::'):
        break
    if line == '' and header:
        header_blank_after.append(len(header) - 1)
        continue
    if line.startswith('use ') or line.startswith('#[path'):
        header.append(line.rstrip())
profile['header_uses'] = header
profile['header_blank_after'] = header_blank_after

# bitflags block
bm = re.search(r'bitflags::bitflags! \{', prod)
assert bm
bstart = prod[:bm.start()].count('\n')
_, bbody = brace_slice(bstart)
# struct doc/attrs are the /// and #[...] directly above pub struct inside
sstart = next(i for i, l in enumerate(lines) if l.strip() == 'pub struct ChatPermissions: u32 {')
# Keep the official-docs line inside the doc verbatim (it sits
# mid-doc, before the Examples section).
_raw_docs = [l.strip()[3:][1:] if l.strip()[3:].startswith(' ') else l.strip()[3:]
             for l in doc_above(sstart)]
while _raw_docs and _raw_docs[-1] == '':
    _raw_docs.pop()
profile['struct_doc'] = '\n'.join(_raw_docs)
sattrs = []
i = sstart - 1
while i >= 0 and lines[i].strip().startswith('#['):
    sattrs.append(lines[i].strip())
    i -= 1
profile['struct_attrs'] = list(reversed(sattrs))

consts = []
pending_doc = []
j = sstart + 1
while j < len(lines):
    s = lines[j].strip()
    if s.startswith('///'):
        pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
        j += 1
        continue
    cm = re.match(r'const (\w+) = (.+)$', s)
    if cm:
        val = cm.group(2)
        # Preserve continuation-line layout verbatim (composite alias).
        while not val.rstrip().endswith(';') and j + 1 < len(lines):
            j += 1
            val += '\n' + lines[j].rstrip()
        assert val.rstrip().endswith(';'), f'const value not terminated: {s!r}'
        entry = {'name': cm.group(1), 'value': val.rstrip().rstrip(';')}
        if pending_doc:
            entry['doc'] = '\n'.join(pending_doc)
        consts.append(entry)
        pending_doc = []
        j += 1
        continue
    if s == '}':
        break
    if s == '':
        pending_doc = []
    j += 1
profile['consts'] = consts

# can_* getters: pub fn can_x(&self) -> bool { self.contains(ChatPermissions::CONST) }
getters = []
for gm in re.finditer(r'pub fn (can_\w+)\(&self\) -> bool \{\s*self\.contains\(ChatPermissions::(\w+)\)\s*\}', prod):
    getters.append({'method': gm.group(1), 'const': gm.group(2)})
profile['getters'] = getters

# Raw struct fields
rm = re.search(r'(?m)^struct ChatPermissionsRaw \{', prod)
assert rm
rstart = prod[:rm.start()].count('\n')
_, rbody = brace_slice(rstart)
raw_fields = {}
raw_order = []
pending_attrs = []
pending_comments = []
pending_doc = []
pending_blank = False
field_re = re.compile(r'^\s*(\w+):')
for line in rbody:
    s = line.strip()
    fm = field_re.match(line)
    if fm and fm.group(1) not in ('struct',):
        fname = fm.group(1)
        rest = line[fm.end():]
        entry = {'type': re.sub(r'\s+', ' ', rest).strip().rstrip(','),
                 'blank_before': pending_blank and bool(raw_fields)}
        if pending_doc:
            entry['doc'] = '\n'.join(pending_doc)
        if pending_comments:
            entry['leading_comments'] = '\n'.join(pending_comments)
        if pending_attrs:
            entry['attrs'] = list(pending_attrs)
        raw_fields[fname] = entry
        raw_order.append(fname)
        pending_doc, pending_comments, pending_attrs = [], [], []
        pending_blank = False
        continue
    if s.startswith('///'):
        pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
    elif s.startswith('//'):
        pending_comments.append(s[2:].strip())
    elif s.startswith('#['):
        pending_attrs.append(s)
    elif s == '':
        pending_blank = True
        pending_doc, pending_comments, pending_attrs = [], [], []
profile['raw_fields'] = raw_fields
profile['raw_field_order'] = raw_order

Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print('consts:', [(c['name'], c['value'][:30]) for c in consts])
print('getters:', len(getters), 'raw:', raw_order)
