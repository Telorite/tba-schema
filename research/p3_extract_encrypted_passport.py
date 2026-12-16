#!/usr/bin/env python3
"""Extract the EncryptedPassportElement profile from teloxide's
`types/encrypted_passport_element.rs`: wrapper struct, untagged
kind enum, and member structs (plain, no impls).

Usage:
  python3 research/p3_extract_encrypted_passport.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/encrypted_passport_element.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-encrypted-passport-profile.json'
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

# walk structs + kind enum in order
i = 0
members = {}
order_names = []
kind_variants = None
kind_attrs = None
while i < len(lines):
    line = lines[i]
    sm = re.match(r'^pub struct (\w+) \{', line)
    em = re.match(r'^pub enum (\w+) \{', line)
    if sm:
        name = sm.group(1)
        depth = 0
        started = False
        end = i
        for j in range(i, len(lines)):
            for ch in lines[j]:
                if ch == '{':
                    depth += 1
                    started = True
                elif ch == '}':
                    depth -= 1
            if started and depth == 0:
                end = j
                break
        body = lines[i:end+1]
        docs = doc_above(i)
        fields, forder = parse_fields(body)
        members[name] = {'official_link': official_of(docs),
                         'struct_doc': clean_doc(docs),
                         'struct_attrs': attrs_above(i),
                         'fields': fields, 'field_order': forder}
        order_names.append(name)
        i = end + 1
        continue
    if em:
        name = em.group(1)
        depth = 0
        started = False
        end = i
        for j in range(i, len(lines)):
            for ch in lines[j]:
                if ch == '{':
                    depth += 1
                    started = True
                elif ch == '}':
                    depth -= 1
            if started and depth == 0:
                end = j
                break
        body = lines[i:end+1]
        variants = []
        for bl in body:
            vm = re.match(r'^\s*(\w+)\((\w+)\),?$', bl)
            if vm:
                variants.append({'variant': vm.group(1), 'type': vm.group(2)})
        if name == 'EncryptedPassportElementKind':
            kind_variants = variants
            kind_attrs = attrs_above(i)
        i = end + 1
        continue
    i += 1

assert re.search(r'(?m)^impl ', prod) is None, 'unexpected impl block (extractor assumes plain structs)'
profile['wrapper'] = members.pop('EncryptedPassportElement')
profile['members'] = members
profile['member_order'] = [n for n in order_names if n != 'EncryptedPassportElement']
profile['kind_variants'] = kind_variants
profile['kind_attrs'] = kind_attrs

Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print('members:', profile['member_order'])
print('kind variants:', [(v['variant'], v['type']) for v in kind_variants])
print('wrapper fields:', profile['wrapper']['field_order'])
