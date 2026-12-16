#!/usr/bin/env python3
"""Extract the Sticker profile from teloxide's `types/sticker.rs`.

Usage:
  python3 research/p3_extract_sticker.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/sticker.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-sticker-profile.json'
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
    field_re = re.compile(r'^\s*(?:pub\s+)?(\w+)\s*:')
    for line in body_lines:
        s = line.strip()
        fm = field_re.match(line)
        if fm and fm.group(1) not in ('pub',) and not s.startswith('#['):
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
    sm = re.match(r'^pub struct (\w+) \{', lines[i])
    em = re.match(r'^pub enum (\w+) \{', lines[i])
    if sm:
        end, body = brace_slice(i)
        fields, order = parse_fields(body)
        _docs = doc_above(i)
        _off = ''
        for _d in _docs:
            _s = _d.strip()[3:].strip()
            if _s.startswith('[The official docs]('):
                _off = _s[_s.index('(')+1:_s.rindex(')')].rstrip('.')
        items.append({'kind': 'struct', 'name': sm.group(1),
                      'official_link': _off,
                      'struct_doc': clean_doc(_docs),
                      'struct_attrs': attrs_above(i),
                      'fields': fields, 'field_order': order})
        i = end
        continue
    if em:
        end, body = brace_slice(i)
        variants = []
        pending_doc = []
        vi = 0
        vlines = body
        while vi < len(vlines):
            s = vlines[vi].strip()
            if s.startswith('///'):
                pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
                vi += 1
                continue
            vm = re.match(r'^(\w+)\s*(?:\((.+)\)|\{)?,?$', s)
            if vm and vm.group(1) not in ('pub', 'enum'):
                v = {'variant': vm.group(1)}
                if vm.group(2):
                    v['payload'] = vm.group(2)
                if pending_doc:
                    v['doc'] = '\n'.join(pending_doc)
                pending_doc = []
                if s.endswith('{') and not s.endswith('{}'):
                    # struct variant: capture inner fields until matching }
                    inner = []
                    depth = 1
                    vi += 1
                    while vi < len(vlines) and depth > 0:
                        il = vlines[vi]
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

# impl method docs per impl type
impl_docs = {}
for type_name in ('Sticker', 'StickerKind', 'StickerType', 'StickerFormatFlags', 'StickerFormat'):
    m = re.search(r'(?m)^impl ' + type_name + r' \{', prod)
    if not m:
        continue
    start = prod[:m.start()].count('\n')
    _, ibody = brace_slice(start)
    pending = []
    docs = {}
    for line in ibody:
        s = line.strip()
        if s.startswith('///'):
            pending.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
            continue
        fm = re.match(r'pub fn (\w+)', s)
        if fm:
            if pending:
                docs[fm.group(1)] = '\n'.join(pending)
            pending = []
        elif s == '':
            pending = []
    impl_docs[type_name] = docs
profile['impl_docs'] = impl_docs

dm = re.search(r'(?m)^impl Deref for Sticker \{', prod)
assert dm
dstart = prod[:dm.start()].count('\n')
profile['deref_doc'] = clean_doc(doc_above(dstart))

Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print('items:', [(it['kind'], it['name']) for it in items])
print('impls:', {k: list(v) for k, v in impl_docs.items()})
