#!/usr/bin/env python3
"""Extract the PollAnswer profile from teloxide's
`types/poll_answer.rs`: struct fields/docs/attrs, VoterDe doc and
fields, Wire struct fields, ActorContext value, error message.

Usage:
  python3 research/p3_extract_poll_answer.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/poll_answer.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-poll-answer-profile.json'
text = Path(src_path).read_text(encoding='utf-8')
lines = text.split('\n')
prod = text.rsplit('\n#[cfg(test)]', 1)[0]

def clean_doc(raw):
    docs = [l.strip()[3:][1:] if l.strip()[3:].startswith(' ') else l.strip()[3:] for l in raw]
    docs = [d for d in docs if not d.startswith('[The official docs](')]
    while docs and docs[-1] == '':
        docs.pop()
    return '\n'.join(docs)

def comment_above(idx):
    """/// and // lines above idx (skipping #[...])."""
    out = []
    i = idx - 1
    while i >= 0:
        s = lines[i].strip()
        if s.startswith('#['):
            i -= 1
            continue
        if s.startswith('///') or s.startswith('//'):
            out.append(lines[i])
            i -= 1
            continue
        break
    out.reverse()
    return out

def doc_above(idx):
    return [l for l in comment_above(idx) if l.strip().startswith('///')]

def attrs_above(idx):
    out = []
    i = idx - 1
    while i >= 0:
        s = lines[i].strip()
        if s.startswith('#['):
            out.append(s)
            i -= 1
            continue
        if s.startswith('//'):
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
    pending_doc, pending_comments, pending_attrs = [], [], []
    pending_blank = False
    field_re = re.compile(r'^\s*(pub\s+)?(\w+)\s*:')
    for line in body_lines:
        s = line.strip()
        fm = field_re.match(line)
        if fm and not s.startswith('#[') and fm.group(2) not in ('pub', 'struct'):
            is_pub = fm.group(1) is not None
            fname = fm.group(2)
            rest = line[fm.end():]
            if '//' in rest:
                rest = rest.split('//')[0]
            entry = {'type': re.sub(r'\s+', ' ', rest).strip().rstrip(','),
                     'is_pub': is_pub,
                     'blank_before': pending_blank and bool(fields)}
            if pending_doc:
                entry['doc'] = '\n'.join(pending_doc)
            if pending_comments:
                entry['leading_comments'] = '\n'.join(pending_comments)
            if pending_attrs:
                entry['attrs'] = list(pending_attrs)
            fields[fname] = entry
            order.append(fname)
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
_lines = prod.split('\n')
_i = 0
while _i < len(_lines):
    line = _lines[_i]
    if line.startswith('#[') or line.startswith('///'):
        break
    if line == '' and header:
        header_blank_after.append(len(header) - 1)
        _i += 1
        continue
    if line.startswith('use '):
        chunk = [line.rstrip()]
        while not chunk[-1].rstrip().endswith(';') and _i + 1 < len(_lines):
            _i += 1
            chunk.append(_lines[_i].rstrip())
        header.append('\n'.join(chunk))
    _i += 1
profile['header_uses'] = header
profile['header_blank_after'] = header_blank_after

m, start, body = find_block(r'(?m)^pub struct PollAnswer \{')
fields, order = parse_fields(body)
profile['struct'] = {'struct_attrs': attrs_above(start),
                     'fields': fields, 'field_order': order}

m, start, body = find_block(r'(?m)^struct VoterDe \{')
def _strip_comment(l):
    s = l.strip()
    if s.startswith('///'):
        s = s[3:]
    elif s.startswith('//'):
        s = s[2:]
    return s[1:] if s.startswith(' ') else s
profile['voter_de_doc'] = '\n'.join(_strip_comment(l) for l in comment_above(start))
vfields, vorder = parse_fields(body)
profile['voter_de_fields'] = vfields
profile['voter_de_field_order'] = vorder

m, start, body = find_block(r"(?m)^struct PollAnswerWire<'a> \{")
wfields, worder = parse_fields(body)
profile['wire_fields'] = wfields
profile['wire_field_order'] = worder
profile['wire_attrs'] = attrs_above(start)

cm = re.search(r'ActorContext::(\w+)', prod)
assert cm
profile['actor_context'] = cm.group(1)
em = re.search(r'Error::custom\("((?:[^"\\]|\\.)*)"\)', prod)
assert em
profile['error_message'] = em.group(1)

Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print('fields:', order)
print('voter_de:', vorder, 'wire:', worder)
print('context:', profile['actor_context'], 'error:', profile['error_message'])
