#!/usr/bin/env python3
"""Extract the MessageEntity profile from teloxide's
`types/message_entity.rs`: structs/enums and verbatim impl blocks.

Usage:
  python3 research/p3_extract_message_entity.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/message_entity.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-message-entity-profile.json'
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
    pending_doc, pending_attrs = [], []
    pending_blank = False
    field_re = re.compile(r'^\s*(pub\s+)?(\w+)\s*:')
    for line in body_lines:
        s = line.strip()
        fm = field_re.match(line)
        if fm and fm.group(2) not in ('pub', 'struct') and not s.startswith('#['):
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

items = []
i = 0
while i < len(lines):
    sm = re.match(r'^pub struct (\w+)', lines[i])
    em = re.match(r'^pub enum (\w+) \{', lines[i])
    if sm:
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
        pending_doc, pending_attrs = [], []
        vi = 0
        while vi < len(body):
            s = body[vi].strip()
            if s.startswith('///'):
                pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
                vi += 1
                continue
            if s.startswith('#['):
                pending_attrs.append(s)
                vi += 1
                continue
            vm = re.match(r'^(\w+)\s*(\{|\(.+)?,?$', s)
            if vm and vm.group(1) not in ('pub', 'enum'):
                v = {'variant': vm.group(1)}
                if pending_doc:
                    v['doc'] = '\n'.join(pending_doc)
                if pending_attrs:
                    v['attrs'] = list(pending_attrs)
                pending_doc, pending_attrs = [], []
                if s.endswith('{') and not s.endswith('{}'):
                    inner = []
                    depth = 1
                    vi += 1
                    while vi < len(body) and depth > 0:
                        il = body[vi]
                        depth += il.count('{') - il.count('}')
                        if depth == 0:
                            break
                        inner.append(il)
                        vi += 1
                    ifields, iorder = parse_fields(inner)
                    v['fields'] = ifields
                    v['field_order'] = iorder
                variants.append(v)
                vi += 1
                continue
            if s == '':
                pending_doc = []
            vi += 1
        items.append({'kind': 'enum', 'name': em.group(1),
                      'doc': clean_doc(doc_above(i)),
                      'attrs': attrs_above(i), 'variants': variants})
        i = end
        continue
    i += 1
profile['items'] = items

# verbatim impl blocks (with preceding // comments and /// docs)
impls = []
for m in re.finditer(r'(?m)^impl(?:<[^>]*>)? (\w+)(?:<[^>]*>)? \{', prod):
    start = prod[:m.start()].count('\n')
    end, body = brace_slice(start)
    pre = []
    k = start - 1
    while k >= 0 and (lines[k].strip().startswith('///') or lines[k].strip().startswith('//')):
        pre.append(lines[k])
        k -= 1
    pre.reverse()
    impls.append({'for_type': m.group(1), 'text': '\n'.join(pre + body)})
profile['impl_blocks'] = impls

Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print('items:', [(it['kind'], it['name']) for it in items])
print('impls:', [(b['for_type'], len(b['text'].split(chr(10)))) for b in impls])
kind = next(it for it in items if it['name'] == 'MessageEntityKind')
print('kind variants:', [(v['variant'], v.get('field_order')) for v in kind['variants']])
