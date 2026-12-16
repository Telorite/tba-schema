#!/usr/bin/env python3
"""Extract the ChatFullInfo profile from teloxide's
`types/chat_full_info.rs`: header, CustomEmojiId newtype, all
structs/enums, and verbatim impl/mod blocks.

Usage:
  python3 research/p3_extract_chat_full.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/chat_full_info.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-chat-full-profile.json'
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

def parse_fields(body_lines):
    fields = {}
    order = []
    pending_doc, pending_attrs, pending_comments = [], [], []
    pending_blank = False
    field_re = re.compile(r'^\s*pub\s+(\w+)\s*:')
    for line in body_lines:
        s = line.strip()
        fm = field_re.match(line)
        if fm:
            fname = fm.group(1)
            rest = line[fm.end():]
            trailing = ''
            if '//' in rest:
                rest, trailing = rest.split('//', 1)
                trailing = trailing.strip()
            entry = {'type': re.sub(r'\s+', ' ', rest).strip().rstrip(','),
                     'blank_before': pending_blank and bool(fields)}
            if pending_doc:
                entry['doc'] = '\n'.join(pending_doc)
            if pending_comments:
                entry['leading_comments'] = '\n'.join(pending_comments)
            if pending_attrs:
                entry['attrs'] = list(pending_attrs)
            if trailing:
                entry['trailing_comment'] = trailing
            fields[fname] = entry
            order.append(fname)
            pending_doc, pending_attrs, pending_comments = [], [], []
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
            pending_doc, pending_attrs, pending_comments = [], [], []
    return fields, order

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

# CustomEmojiId newtype
nm = re.search(r'(?m)^pub struct CustomEmojiId\(pub (\w+)\);', prod)
assert nm
nstart = prod[:nm.start()].count('\n')
profile['custom_emoji_id'] = {'inner_type': nm.group(1),
                              'struct_doc': clean_doc(doc_above(nstart)),
                              'struct_attrs': attrs_above(nstart)}

items = []
i = 0
while i < len(lines):
    sm = re.match(r'^pub struct (\w+) \{', lines[i])
    em = re.match(r'^pub enum (\w+) \{', lines[i])
    if sm and sm.group(1) != 'CustomEmojiId':
        end, body = brace_slice(i)
        fields, order = parse_fields(body)
        docs = doc_above(i)
        off = ''
        for d in docs:
            s = d.strip()[3:].strip()
            if s.startswith('[The official docs]('):
                off = s[s.index('(')+1:s.rindex(')')].rstrip('.')
        items.append({'kind': 'struct', 'name': sm.group(1),
                      'official_link': off,
                      'struct_doc': clean_doc(docs),
                      'struct_attrs': attrs_above(i),
                      'fields': fields, 'field_order': order})
        i = end
        continue
    if em:
        end, body = brace_slice(i)
        variants = []
        for line in body:
            vm = re.match(r'^\s*(\w+)(?:\((.+)\))?,?$', line)
            if vm and vm.group(1) not in ('pub', 'enum'):
                v = {'variant': vm.group(1)}
                if vm.group(2):
                    v['payload'] = vm.group(2)
                variants.append(v)
        items.append({'kind': 'enum', 'name': em.group(1),
                      'doc': clean_doc(doc_above(i)),
                      'attrs': attrs_above(i), 'variants': variants})
        i = end
        continue
    i += 1
profile['items'] = items

# verbatim impl blocks for ChatFullInfo (2 blocks in order)
impls = []
pos = 0
while True:
    m = re.search(r'(?m)^impl ChatFullInfo \{', prod[pos:])
    if not m:
        break
    start = prod[:pos + m.start()].count('\n')
    end, body = brace_slice(start)
    # include immediately preceding doc lines (e.g. /// Getters)
    pre = []
    k = start - 1
    while k >= 0 and lines[k].strip().startswith('///'):
        pre.append(lines[k])
        k -= 1
    pre.reverse()
    impls.append('\n'.join(pre + body))
    pos = prod[:pos + m.start()].count('\n') and sum(len(l) + 1 for l in lines[:end])
    pos = sum(len(l) + 1 for l in lines[:end])
profile['impl_blocks'] = impls

# verbatim serde_helper mod
mm = re.search(r'(?m)^mod serde_helper \{', prod)
assert mm
mstart = prod[:mm.start()].count('\n')
_, mbody = brace_slice(mstart)
profile['serde_helper'] = '\n'.join(mbody)

Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print('items:', [(it['kind'], it['name']) for it in items])
print('impl blocks:', len(impls), [len(b.split(chr(10))) for b in impls])
print('methods predicates:', re.findall(r'pub fn (\w+)', impls[0]) if impls else [])
print('methods getters:', re.findall(r'pub fn (\w+)', impls[1]) if len(impls) > 1 else [])
