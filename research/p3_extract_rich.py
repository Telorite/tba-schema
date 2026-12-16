#!/usr/bin/env python3
"""Extract the rich_message profile from teloxide's
`types/rich_message.rs`: header uses, all structs (fields/docs/
attrs), RichText/RichTextObject/KnownRichTextObject/RichBlock/
RichBlockKind enums, macro invocations, known type literals, and
RichMessageButton impl docs.

Usage:
  python3 research/p3_extract_rich.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/rich_message.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-rich-profile.json'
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

def struct_entry(name, pub=True):
    pat = r'(?m)^' + ('pub ' if pub else '') + r'struct ' + name + r' \{'
    m, start, body = find_block(pat)
    fields, order = parse_fields(body)
    return {'struct_doc': clean_doc(doc_above(start)),
            'struct_attrs': attrs_above(start),
            'fields': fields, 'field_order': order}

def enum_variants(body_lines):
    variants = []
    pending_doc = []
    for line in body_lines:
        s = line.strip()
        if s.startswith('///'):
            pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
            continue
        vm = re.match(r'^(\w+)(?:\((.+)\))?,?$', s)
        if vm and vm.group(1) not in ('pub', 'enum'):
            v = {'variant': vm.group(1)}
            if vm.group(2):
                v['payload'] = vm.group(2)
            if pending_doc:
                v['doc'] = '\n'.join(pending_doc)
            variants.append(v)
            pending_doc = []
        elif s == '':
            pending_doc = []
    return variants

profile = {}
# header uses with grouping (multi-line use statements joined)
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

profile['rich_message'] = struct_entry('RichMessage')
profile['rich_message_button'] = struct_entry('RichMessageButton')

m, start, body = find_block(r'(?m)^pub enum RichText \{')
profile['rich_text_enum'] = {'doc': clean_doc(doc_above(start)),
                             'attrs': attrs_above(start),
                             'variants': enum_variants(body)}

m, start, body = find_block(r'(?m)^pub enum RichTextObject \{')
profile['rich_text_object_enum'] = {'doc': clean_doc(doc_above(start)),
                                    'attrs': attrs_above(start),
                                    'variants': enum_variants(body)}

m, start, body = find_block(r'(?m)^enum KnownRichTextObject \{')
profile['known_enum'] = {'attrs': attrs_above(start),
                         'variants': enum_variants(body)}

# is_known literals
im = re.search(r'fn is_known_rich_text_type.*?matches!\(\s*type_name,(.*?)\n    \)', prod, re.S)
assert im
profile['known_literals'] = re.findall(r'"([^"]+)"', im.group(1))

# RichBlock Deserialize known literals
bm = re.search(r'match type_name \{(.*?)=> serde_json::from_value::<RichBlockKind>', prod, re.S)
assert bm
profile['known_block_literals'] = re.findall(r'"([^"]+)"', bm.group(1))

# macro invocations
wm = re.search(r'rich_text_wrapper!\s*\{(.*?)\n\}', prod, re.S)
profile['wrapper_pairs'] = [
    {'type': a, 'variant': b}
    for a, b in re.findall(r'(\w+)\s*=>\s*(\w+)', wm.group(1))
] if wm else []
profile['link_triples'] = [
    {'type': a, 'variant': b, 'field': c}
    for a, b, c in re.findall(r'rich_text_link!\((\w+),\s*(\w+),\s*(\w+)\)', prod)
]
profile['from_invocations'] = [
    {'type': a, 'variant': b}
    for a, b in re.findall(r'rich_text_from!\((\w+),\s*(\w+)\)', prod)
]
bm2 = re.search(r'rich_text_block!\(([^)]*)\)', prod)
profile['block_macro_types'] = re.findall(r'\w+', bm2.group(1)) if bm2 else []

# standalone structs (not macro-generated)
standalone = {}
for name in ('RichTextDateTime', 'RichTextTextMention', 'RichTextCustomEmoji',
             'RichTextMathematicalExpression', 'RichTextButton', 'RichTextAnchor',
             'RichBlockCaption', 'RichBlockTableCell', 'RichBlockListItem',
             'RichBlockSectionHeading', 'RichBlockPreformatted', 'RichBlockDivider',
             'RichBlockMathematicalExpression', 'RichBlockAnchor', 'RichBlockList',
             'RichBlockBlockQuotation', 'RichBlockExpandableBlockQuotation',
             'RichBlockPullQuotation', 'RichBlockCollage', 'RichBlockSlideshow',
             'RichBlockTable', 'RichBlockButtons', 'RichBlockDocument',
             'RichBlockDetails', 'RichBlockMap', 'RichBlockAnimation',
             'RichBlockAudio', 'RichBlockPhoto', 'RichBlockVideo', 'RichBlockVoiceNote'):
    standalone[name] = struct_entry(name)
profile['standalone_structs'] = standalone

m, start, body = find_block(r'(?m)^pub enum RichBlock \{')
profile['rich_block_enum'] = {'doc': clean_doc(doc_above(start)),
                              'attrs': attrs_above(start),
                              'variants': enum_variants(body)}
m, start, body = find_block(r'(?m)^pub enum RichBlockKind \{')
profile['rich_block_kind_enum'] = {'doc': clean_doc(doc_above(start)),
                                   'attrs': attrs_above(start),
                                   'variants': enum_variants(body)}

# RichMessageButton impl method docs
impl_docs = {}
start = text[:re.search(r'(?m)^impl RichMessageButton \{', prod).start()].count('\n')
_, ibody = brace_slice(start)
pending = []
for line in ibody:
    s = line.strip()
    if s.startswith('///'):
        pending.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
        continue
    fm = re.match(r'pub fn (\w+)', s)
    if fm:
        if pending:
            impl_docs[fm.group(1)] = '\n'.join(pending)
        pending = []
    elif s == '':
        pending = []
profile['button_impl_docs'] = impl_docs

Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print('wrapper:', len(profile['wrapper_pairs']), 'links:', len(profile['link_triples']),
      'from:', len(profile['from_invocations']), 'block_macro:', profile['block_macro_types'])
print('known literals:', len(profile['known_literals']), 'block literals:', len(profile['known_block_literals']))
print('standalone:', len(standalone))
print('richtext variants:', [v['variant'] for v in profile['rich_text_enum']['variants']])
print('known variants:', len(profile['known_enum']['variants']), 'blockkind:', len(profile['rich_block_kind_enum']['variants']))
