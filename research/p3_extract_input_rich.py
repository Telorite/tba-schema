#!/usr/bin/env python3
"""Extract the InputRichMessage profile from teloxide's
`types/input_rich_message.rs`: header uses, main structs,
rich_wire_struct! invocations, rich_tagged_input! invocations,
and impl method docs.

Usage:
  python3 research/p3_extract_input_rich.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/input_rich_message.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-input-rich-profile.json'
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

def parse_fields(body_lines, pub_only=False):
    fields = {}
    order = []
    pending_doc, pending_attrs = [], []
    pending_blank = False
    field_re = re.compile(r'^\s*(pub\s+)?(\w+)\s*:')
    for line in body_lines:
        s = line.strip()
        fm = field_re.match(line)
        if fm and fm.group(2) not in ('pub', 'struct') and not s.startswith('#['):
            if pub_only and fm.group(1) is None:
                continue
            fname = fm.group(2)
            rest = line[fm.end():]
            if '//' in rest:
                rest = rest.split('//')[0]
            entry = {'type': re.sub(r'\s+', ' ', rest).strip().rstrip(','),
                     'is_pub': fm.group(1) is not None,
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
_hlines = prod.split('\n')
_hi = 0
while _hi < len(_hlines):
    line = _hlines[_hi]
    if line.startswith('macro_rules!'):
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

# main structs
for name in ('InputRichMessage', 'InputRichMessageContent'):
    m = re.search(r'(?m)^pub struct ' + name + r' \{', prod)
    assert m, name
    start = prod[:m.start()].count('\n')
    _, body = brace_slice(start)
    fields, order = parse_fields(body)
    profile[name] = {'struct_doc': clean_doc(doc_above(start)),
                     'struct_attrs': attrs_above(start),
                     'fields': fields, 'field_order': order}

# ChatJoinRequestQueryResult enum
m = re.search(r'(?m)^pub enum ChatJoinRequestQueryResult \{', prod)
assert m
start = prod[:m.start()].count('\n')
_, body = brace_slice(start)
variants = []
for line in body:
    vm = re.match(r'^\s*(\w+),?$', line)
    if vm and vm.group(1) not in ('pub', 'enum'):
        variants.append(vm.group(1))
profile['query_result_enum'] = {'doc': clean_doc(doc_above(start)),
                                'attrs': attrs_above(start), 'variants': variants}

# rich_wire_struct! invocations
wire_structs = []
for wm in re.finditer(r'rich_wire_struct!\s*\{', prod):
    wstart = prod[:wm.start()].count('\n')
    wend, wbody = brace_slice(wstart)
    wtext = '\n'.join(wbody)
    hm = re.search(r'pub struct\s+(\w+)\s*=>\s*(\w+)\s*\{', wtext, re.S)
    assert hm, wbody[:3]
    # struct doc/attrs are the /// and #[...] inside before pub struct
    inner_lines = wbody
    struct_line_rel = next(i for i, l in enumerate(inner_lines) if re.match(r'^\s*pub struct ', l))
    docs = []
    k = struct_line_rel - 1
    sattrs = []
    while k >= 0:
        s = inner_lines[k].strip()
        if s.startswith('#['):
            sattrs.append(s)
        elif s.startswith('///'):
            docs.append(inner_lines[k])
        else:
            break
        k -= 1
    docs.reverse()
    sattrs.reverse()
    # fields between struct line and closing of struct (first '}' at indent 4 close)
    fbody = inner_lines[struct_line_rel:]
    fields = {}
    forder = []
    pending_doc, pending_attrs = [], []
    fi = 1
    while fi < len(fbody):
        line = fbody[fi]
        s = line.strip()
        if s.startswith('}'):
            break
        fm = re.match(r'^\s*pub (\w+):', line)
        if fm:
            fname = fm.group(1)
            raw_lines = [line.rstrip()]
            rest = line[fm.end():]
            # collect until ';' possibly multi-line
            parts = [rest]
            while not rest.rstrip().endswith(';') and fi + 1 < len(fbody):
                fi += 1
                parts.append(fbody[fi])
                raw_lines.append(fbody[fi].rstrip())
                rest = fbody[fi]
            joined = re.sub(r'\s+', ' ', ' '.join(parts)).strip().rstrip(';')
            if '=>' in joined:
                segs = [p.strip() for p in joined.split('=>')]
                entry = {'public_type': segs[0], 'wire_type': segs[1], 'convert': segs[2]}
            else:
                entry = {'public_type': joined, 'wire_type': joined, 'convert': 'rich_identity'}
            if pending_doc:
                entry['doc'] = '\n'.join(pending_doc)
            if pending_attrs:
                entry['attrs'] = list(pending_attrs)
            entry['raw'] = '\n'.join(raw_lines)
            fields[fname] = entry
            forder.append(fname)
            pending_doc, pending_attrs = [], []
            fi += 1
            continue
        if s.startswith('///'):
            pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
        elif s.startswith('#['):
            pending_attrs.append(s)
        elif s == '':
            pending_doc, pending_attrs = [], []
        fi += 1
    wire_structs.append({'name': hm.group(1), 'wire_name': hm.group(2),
                         'struct_doc': clean_doc(docs), 'struct_attrs': sattrs,
                         'fields': fields, 'field_order': forder})
profile['wire_structs'] = wire_structs

# rich_tagged_input! invocations
tagged = []
for tm in re.finditer(r'rich_tagged_input!\s*\{', prod):
    tstart = prod[:tm.start()].count('\n')
    tend, tbody = brace_slice(tstart)
    ttext = '\n'.join(tbody)
    hm = re.search(r'pub enum (\w+) => (\w+) \{', ttext)
    assert hm
    enum_line_rel = next(i for i, l in enumerate(tbody) if re.match(r'^\s*pub enum ', l))
    docs = []
    k = enum_line_rel - 1
    while k >= 0 and tbody[k].strip().startswith('///'):
        docs.append(tbody[k])
        k -= 1
    docs.reverse()
    variant_entries = []
    pending_doc = []
    # Variant lines may wrap; match on whitespace-normalized text per
    # logical variant chunk (docs attach to the following variant).
    chunks = []
    cur = []
    for line in tbody[enum_line_rel+1:]:
        s = line.strip()
        if s.startswith('///'):
            if cur:
                chunks.append(('variant', cur))
                cur = []
            chunks.append(('doc', s))
            continue
        if s == '}':
            break
        if s:
            cur.append(line.rstrip())
            if s.rstrip().endswith(','):
                chunks.append(('variant', cur))
                cur = []
    if cur:
        chunks.append(('variant', cur))
    pending_doc = []
    for kind_c, payload_c in chunks:
        if kind_c == 'doc':
            s = payload_c
            pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
            continue
        joined = re.sub(r'\s+', ' ', ' '.join(x.strip() for x in payload_c))
        vm = re.search(r'(\w+)\((.+)\)\s*=>\s*"([^"]+)"', joined)
        assert vm, joined
        v = {'variant': vm.group(1), 'payload': vm.group(2), 'tag': vm.group(3),
             'raw': '\n'.join(payload_c)}
        if pending_doc:
            v['doc'] = '\n'.join(pending_doc)
        variant_entries.append(v)
        pending_doc = []
    tagged.append({'name': hm.group(1), 'wire_name': hm.group(2),
                   'doc': clean_doc(docs), 'variants': variant_entries})
profile['tagged_inputs'] = tagged

# impl docs: InputRichMessage + InputRichBlockButtons
for type_name in ('InputRichMessage', 'InputRichBlockButtons'):
    m = re.search(r'(?m)^impl ' + type_name + r' \{', prod)
    if not m:
        continue
    start = prod[:m.start()].count('\n')
    _, ibody = brace_slice(start)
    docs = {}
    pending = []
    for line in ibody:
        s = line.strip()
        if s.startswith('///'):
            pending.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
            continue
        fm = re.match(r'pub (?:const )?fn (\w+)', s)
        if fm:
            if pending:
                docs[fm.group(1)] = '\n'.join(pending)
            pending = []
        elif s == '':
            pending = []
    profile.setdefault('impl_docs', {})[type_name] = docs

Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print('wire_structs:', [(w['name'], w['field_order']) for w in wire_structs])
print('tagged:', [(t['name'], len(t['variants'])) for t in tagged])
print('impl_docs:', {k: list(v) for k, v in profile.get('impl_docs', {}).items()})
