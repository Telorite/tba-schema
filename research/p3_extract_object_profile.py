#!/usr/bin/env python3
"""Extract the object compatibility profile for discriminator-omitted
member structs from teloxide's hand-written type files.

For every type in the `discriminator-field-omitted` category of
research/p3-object-inventory.json whose teloxide definition is a
standalone file containing exactly one plain struct, record:
  - the file path (relative to teloxide-core/src/types/),
  - per-field Rust type text as written in teloxide,
  - whether the struct slice carries serde flatten/custom-serde fns
    (excluded from the first generation slice when present).

Usage:
  python3 research/p3_extract_object_profile.py \
    [inventory.json] [teloxide types dir] [documented-ir.json] [out.json]
"""
import json, re, sys
from pathlib import Path

inv_path = sys.argv[1] if len(sys.argv) > 1 else 'research/p3-object-inventory.json'
types_dir = Path(sys.argv[2] if len(sys.argv) > 2 else 'crates/teloxide-core/src/types')
doc_path = sys.argv[3] if len(sys.argv) > 3 else 'research/p0/cpp/documented-ir.json'
out_path = sys.argv[4] if len(sys.argv) > 4 else 'tests/fixtures/teloxide-object-profile.json'

inv = json.load(open(inv_path))
doc = json.load(open(doc_path))
doc_objs = {o['name']: o for o in doc['objects']}

def struct_slice(text, name):
    m = re.search(r'pub struct ' + re.escape(name) + r'\b', text)
    if not m:
        return None
    start = m.start()
    # walk back over attributes/doc comments immediately above
    lines_start = text.rfind('\n', 0, start)
    # find opening brace
    brace = text.index('{', start)
    depth = 0
    for i in range(brace, len(text)):
        if text[i] == '{':
            depth += 1
        elif text[i] == '}':
            depth -= 1
            if depth == 0:
                return text[start:i+1]
    return None

def doc_lines_above(text, pos):
    """Contiguous /// lines immediately above byte pos (skipping #[...] attr lines)."""
    lines = text[:pos].split('\n')
    if lines and lines[-1] == '':
        lines.pop()
    docs = []
    for line in reversed(lines):
        s = line.strip()
        if s.startswith('#['):
            continue
        if s.startswith('///'):
            docs.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
        else:
            break
    docs.reverse()
    return docs

def clean_doc(docs):
    # drop trailing official-docs paragraph (generator re-adds it)
    while docs and docs[-1] == '':
        docs.pop()
    if docs and docs[-1].startswith('[The official docs]('):
        docs.pop()
        while docs and docs[-1] == '':
            docs.pop()
    return '\n'.join(docs)

def parse_fields(sl):
    # strip doc comment lines, then pub fields with (possibly multi-line) types
    body = sl[sl.index('{')+1:sl.rindex('}')]
    body = re.sub(r'(?m)^\s*///.*$', '', body)
    body = re.sub(r'(?m)^\s*#\[.*\]\s*$', '', body)
    fields = {}
    # field lines: name: Type,  (type may wrap across lines until comma at depth 0)
    pat = re.compile(r'pub\s+(?:r#)?(\w+)\s*:')
    matches = list(pat.finditer(body))
    for idx, m in enumerate(matches):
        name = m.group(1)
        seg_start = m.end()
        seg_end = matches[idx+1].start() if idx+1 < len(matches) else len(body)
        seg = body[seg_start:seg_end].split('//')[0].strip().rstrip(',').strip()
        seg = re.sub(r'\s+', ' ', seg)
        # drop trailing attr remnants
        fields[name] = seg
    return fields

profile = {}
skipped = []
for row in inv['diff_rows']:
    if row['category'] != 'discriminator-field-omitted':
        continue
    name = row['type']
    rel = row.get('file')
    if not rel:
        skipped.append({'type': name, 'reason': 'no teloxide file'})
        continue
    text = (types_dir / rel).read_text(encoding='utf-8', errors='ignore')
    # standalone file = exactly one `pub struct <name>` and no pub enum in file
    if len(re.findall(r'(?m)^pub struct \w+', text)) != 1 or re.search(r'(?m)^pub enum \w+', text):
        skipped.append({'type': name, 'reason': 'not standalone struct file', 'file': rel})
        continue
    sl = struct_slice(text, name)
    if sl is None:
        skipped.append({'type': name, 'reason': 'slice not found', 'file': rel})
        continue
    if '#[serde(flatten)]' in sl or 'deserialize_with' in sl or 'serialize_with' in sl:
        skipped.append({'type': name, 'reason': 'flatten/custom-serde in struct slice', 'file': rel})
        continue
    fields = parse_fields(sl)
    entry = {'file': rel, 'fields': fields}
    # struct + field doc overrides (verbatim text without /// prefixes)
    mpos = re.search(r'pub struct ' + re.escape(name) + r'\b', text)
    raw_docs = doc_lines_above(text, mpos.start())
    official = ''
    for dline in raw_docs:
        if dline.startswith('[The official docs]('):
            official = dline[dline.index('(')+1:dline.rindex(')')].rstrip('.')
    entry['official_link'] = official
    sdoc = clean_doc(list(raw_docs))
    if sdoc:
        entry['struct_doc'] = sdoc
    field_docs = {}
    field_attrs = {}
    field_comments = {}
    field_leading = {}
    pending = []
    pending_attrs = []
    pending_comments = []
    attr_re = re.compile(r'^\s*#\[')
    field_re = re.compile(r'^\s*pub\s+(?:r#)?(\w+)\s*:')
    in_struct = False
    for line in text[mpos.start():].split('\n'):
        if not in_struct:
            if '{' in line:
                in_struct = True
            continue
        if line.startswith('}'):
            break
        s = line.strip()
        fm = field_re.match(line)
        if fm:
            fname = fm.group(1)
            if pending:
                field_docs[fname] = '\n'.join(pending)
            if pending_attrs:
                field_attrs[fname] = list(pending_attrs)
            if pending_comments:
                field_leading[fname] = '\n'.join(pending_comments)
            # trailing comment on the field declaration line
            code_part = line.split('//')[0]
            if '//' in line:
                field_comments[fname] = line.split('//', 1)[1].strip()
            pending, pending_attrs, pending_comments = [], [], []
        elif s.startswith('///'):
            pending.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
        elif s.startswith('//'):
            pending_comments.append(s[2:].strip())
        elif attr_re.match(line):
            pending_attrs.append(s)
        elif s == '':
            pending, pending_attrs, pending_comments = [], [], []
    if field_docs:
        entry['field_docs'] = field_docs
    if field_attrs:
        entry['field_attrs'] = field_attrs
    if field_comments:
        entry['field_comments'] = field_comments
    if field_leading:
        entry['field_leading_comments'] = field_leading
    # impl block: setter presence/must_use/param names/docs + new() generics mode
    impl_m = re.search(r'(?m)^impl ' + re.escape(name) + r' \{', text)
    if impl_m:
        impl_text = text[impl_m.start():]
        setters = []
        setter_must_use = {}
        setter_params = {}
        setter_docs = {}
        lines = impl_text.split('\n')
        pending_doc = []
        pending_must = False
        fn_re = re.compile(r'^\s*pub fn (\w+)(?:<[^>]*>)?\(mut self(?:,\s*(\w+):)?')
        for line in lines:
            s = line.strip()
            fm = fn_re.match(line)
            if fm:
                fname = fm.group(1)
                if fname != 'new':
                    setters.append(fname)
                    setter_must_use[fname] = pending_must
                    if fm.group(2) and fm.group(2) != 'val':
                        setter_params[fname] = fm.group(2)
                    if pending_doc:
                        setter_docs[fname] = '\n'.join(pending_doc)
                else:
                    if pending_doc:
                        entry['new_doc'] = '\n'.join(pending_doc)
                pending_doc, pending_must = [], False
                continue
            if s.startswith('///'):
                pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
            elif s.startswith('#[must_use]'):
                pending_must = True
            elif s == '' or s.startswith('#['):
                if s == '':
                    pending_doc, pending_must = [], False
            elif s.startswith('pub fn') or s.startswith('fn '):
                pending_doc, pending_must = [], False
        entry['setters'] = setters
        entry['setter_must_use'] = setter_must_use
        new_match = re.search(r'pub fn new(?:<([^>]*)>)?\s*\(', impl_text)
        if new_match:
            # param names in signature order + Self init field order
            sig_end = impl_text.index('-> Self', new_match.start())
            sig = impl_text[new_match.end():sig_end]
            params = []
            depth = 1  # inside the opening paren of the param list
            cur = ''
            for ch in sig:
                if ch in '(<[':
                    depth += 1
                    cur += ch
                elif ch in ')>]':
                    depth -= 1
                    if depth == 0:
                        break
                    cur += ch
                elif ch == ',' and depth == 1:
                    params.append(cur.strip())
                    cur = ''
                else:
                    cur += ch
            if cur.strip():
                params.append(cur.strip())
            param_names = [p.split(':')[0].strip() for p in params if p]
            if param_names:
                entry['new_params'] = param_names
            self_m = re.search(r'\{\s*Self\s*\{', impl_text[new_match.start():])
            if self_m:
                body_start = new_match.start() + self_m.end()
                # Slice the Self{...} initializer by brace counting
                # (handles both multi-line and single-line forms),
                # then read field entries in order: `name:` or
                # shorthand `name,` at entry boundaries.
                self_pos = impl_text.index('Self', new_match.start() + self_m.start())
                brace = impl_text.index('{', self_pos)
                depth = 0
                init_end = None
                for i in range(brace, len(impl_text)):
                    if impl_text[i] == '{':
                        depth += 1
                    elif impl_text[i] == '}':
                        depth -= 1
                        if depth == 0:
                            init_end = i
                            break
                if init_end is not None:
                    block = impl_text[brace+1:init_end]
                    # strip the outer Self { ... } wrapper level: entries are
                    # the top-level comma-separated segments
                    entries = []
                    d2 = 0
                    cur = ''
                    for ch in block:
                        if ch in '{(<[':
                            d2 += 1
                        elif ch in '})>]':
                            d2 -= 1
                        if ch == ',' and d2 == 0:
                            entries.append(cur.strip())
                            cur = ''
                        else:
                            cur += ch
                    if cur.strip():
                        entries.append(cur.strip())
                    init_order = []
                    for e in entries:
                        mm = re.match(r'(\w+)', e)
                        if mm:
                            init_order.append(mm.group(1))
                    init_order = [n for n in init_order if n != 'Self']
                    if init_order:
                        entry['new_init_order'] = init_order
        if new_match:
            gens_raw = new_match.group(1)
            if gens_raw:
                gens = [g.strip() for g in gens_raw.split(',')]
                entry['new_generics'] = 'plain' if gens == ['S'] else 'numbered'
            else:
                entry['new_generics'] = 'plain'
        else:
            entry['new_generics'] = 'none'
        if setter_params:
            entry['setter_params'] = setter_params
        if setter_docs:
            entry['setter_docs'] = setter_docs
    else:
        entry['setters'] = []
        entry['setter_must_use'] = {}
    # object-level attributes directly above struct (serde_with etc.)
    m = re.search(r'pub struct ' + re.escape(name) + r'\b', text)
    above = text[max(0, m.start()-600):m.start()]
    attrs = re.findall(r'(?m)^(#\[[^\]]*\])\s*$', above)
    if attrs:
        entry['struct_attrs'] = attrs
    profile[name] = entry

out = {
    'source': 'teloxide types/** at parity fork commit (see research/p3-object-inventory.json)',
    'objects': profile,
    'skipped': skipped,
}
Path(out_path).write_text(json.dumps(out, indent=1, sort_keys=True) + '\n')
print(f'profile objects: {len(profile)} skipped: {len(skipped)}')
for s in skipped:
    print(' skip', s)
