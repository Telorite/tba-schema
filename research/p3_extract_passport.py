#!/usr/bin/env python3
"""Extract the PassportElementError object profile from teloxide's
hand-written `types/passport_element_error.rs`.

Captures, in file order:
  - wrapper struct (doc/attrs/fields) + its impl (new/setters)
  - wrapper Kind enum variants (variant, rename?, member type)
  - member structs: doc/attrs/fields (name/raw/type/attrs/doc/
    blank_before) and impls (new generics/params/where/init
    entries, setters with must_use/generics/param/where/assigns)
  - `<Member>Type` enums: variant names in order

Usage:
  python3 research/p3_extract_passport.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/passport_element_error.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-passport-profile.json'
text = Path(src_path).read_text(encoding='utf-8')
lines = text.split('\n')

def clean_doc(raw_lines):
    docs = [l.strip()[3:][1:] if l.strip()[3:].startswith(' ') else l.strip()[3:] for l in raw_lines]
    docs = [d for d in docs if not d.startswith('[The official docs](')]
    while docs and docs[-1] == '':
        docs.pop()
    return '\n'.join(docs)

def doc_block_above(idx):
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
    """(end_idx_exclusive, body_lines); braces in strings/comments ignored."""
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
    field_re = re.compile(r'^\s*pub\s+(r#)?(\w+)\s*:')
    for line in body_lines:
        s = line.strip()
        fm = field_re.match(line)
        if fm:
            raw = bool(fm.group(1))
            fname = fm.group(2)
            rest = line[fm.end():]
            if '//' in rest:
                rest = rest.split('//')[0]
            ty = re.sub(r'\s+', ' ', rest).strip().rstrip(',')
            entry = {'type': ty, 'raw': raw,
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

def split_top(sig):
    parts = []
    depth = 0
    cur = ''
    prev = ''
    for ch in sig:
        if ch in '(<[':
            depth += 1
        elif ch in ')>]' and prev != '-':  # skip '->' arrow in Fn bounds
            depth -= 1
        if ch == ',' and depth == 0:
            parts.append(cur.strip())
            cur = ''
        else:
            cur += ch
        prev = ch
    if cur.strip():
        parts.append(cur.strip())
    return parts

def parse_impl(impl_lines):
    """Return {new: {...}|None, setters: {name: {...}}, setter_order}."""
    out = {'setters': {}, 'setter_order': []}
    pending_doc, pending_attrs = [], []
    fn_re = re.compile(r'^\s*pub fn (r#)?(\w+)')
    idx = 0
    while idx < len(impl_lines):
        line = impl_lines[idx]
        s = line.strip()
        fm = fn_re.match(line)
        if fm:
            fname = fm.group(2)
            raw_name = bool(fm.group(1))
            # signature lines until body '{'
            sig_lines = [line.strip()]
            j = idx
            brace_line = None
            while brace_line is None and j < len(impl_lines):
                if '{' in impl_lines[j]:
                    brace_line = j
                    break
                j += 1
                if j < len(impl_lines):
                    sig_lines.append(impl_lines[j].strip())
            sig_flat = re.sub(r'\s+', ' ', ' '.join(sig_lines))
            # body until matching close (string/comment-aware count)
            body_lines = []
            depth = 0
            started = False
            kk = brace_line
            closed = None
            while kk < len(impl_lines):
                text_line = impl_lines[kk]
                j = 0
                in_str = False
                esc = False
                while j < len(text_line):
                    ch = text_line[j]
                    nxt = text_line[j+1] if j + 1 < len(text_line) else ''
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
                    j += 1
                if started and depth == 0:
                    closed = kk
                    break
                if kk > brace_line:
                    body_lines.append(impl_lines[kk])
                kk += 1
            # generics (balanced)
            generics = None
            gm = re.search(r'fn (?:r#)?\w+<', sig_flat)
            if gm:
                d = 0
                for t in range(gm.end() - 1, len(sig_flat)):
                    if sig_flat[t] == '<':
                        d += 1
                    elif sig_flat[t] == '>' and (t == 0 or sig_flat[t-1] != '-'):
                        d -= 1
                        if d == 0:
                            generics = sig_flat[gm.end():t].strip()
                            break
            # params (depth-aware)
            p_open = sig_flat.index('(', gm.start() if gm else 0)
            d = 0
            p_close = None
            for t in range(p_open, len(sig_flat)):
                if sig_flat[t] in '(<[':
                    d += 1
                elif sig_flat[t] in ')>]':
                    d -= 1
                    if d == 0:
                        p_close = t
                        break
            plist = sig_flat[p_open+1:p_close].strip()
            params = []
            for part in split_top(plist):
                if ':' in part:
                    nm, ty = part.split(':', 1)
                    params.append({'name': nm.strip().removeprefix('r#'),
                                   'raw': nm.strip().startswith('r#'),
                                   'type': ty.strip()})
                else:
                    params.append({'name': part.strip(), 'raw': False, 'type': ''})
            where_m = re.search(r'\bwhere\s+(.+?)\s*$', sig_flat)
            # assigns from body
            assigns = []
            for bl in body_lines:
                am = re.match(r'\s*self\.(?:r#)?(\w+)\s*=\s*(.+?);?\s*$', bl)
                if am:
                    assigns.append({'field': am.group(1),
                                    'expr': am.group(2).rstrip(';')})
            if fname == 'new':
                # init entries from Self{...} in body text
                body_text = '\n'.join(body_lines)
                init_entries = []
                sm = re.search(r'Self\s*\{', body_text)
                if sm:
                    b_open = body_text.index('{', sm.start())
                    d = 0
                    b_close = None
                    for t in range(b_open, len(body_text)):
                        if body_text[t] == '{':
                            d += 1
                        elif body_text[t] == '}':
                            d -= 1
                            if d == 0:
                                b_close = t
                                break
                    block = body_text[b_open+1:b_close]
                    for e in split_top(block.replace('\n', ' ')):
                        e = e.strip()
                        if not e:
                            continue
                        mm = re.match(r'(?:r#)?(\w+)(?::\s*(.+))?$', e, re.S)
                        if mm:
                            ent = {'field': mm.group(1)}
                            if mm.group(2) is not None:
                                ent['expr'] = re.sub(r'\s+', ' ', mm.group(2)).strip()
                            init_entries.append(ent)
                out['new'] = {
                    'generics': generics,
                    'params': params,
                    'init': init_entries,
                }
                if where_m:
                    out['new']['where_clause'] = where_m.group(1).strip().rstrip('{').strip().rstrip(',')
            else:
                # setter params: (mut self, val: Ty)
                val_param = None
                no_param = True
                for prm in params:
                    if prm['name'] != 'mut self' and prm['name'] != 'self':
                        val_param = prm
                        no_param = False
                st = {
                    'raw_name': raw_name,
                    'must_use': any('must_use' in a for a in pending_attrs),
                    'no_param': no_param,
                }
                if generics:
                    st['generics'] = generics
                if where_m:
                    st['where_clause'] = where_m.group(1).strip().rstrip('{').strip().rstrip(',')
                if val_param:
                    st['param'] = val_param
                if assigns:
                    st['assigns'] = assigns
                if pending_doc:
                    st['doc'] = '\n'.join(pending_doc)
                out['setters'][fname] = st
                out['setter_order'].append(fname)
            pending_doc, pending_attrs = [], []
            idx = (closed + 1) if closed is not None else len(impl_lines)
            continue
        if s.startswith('///'):
            pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
        elif s.startswith('#['):
            pending_attrs.append(s)
        elif s == '':
            pending_doc, pending_attrs = [], []
        idx += 1
    return out

profile = {'members': {}, 'file_order': [], 'type_enums': {}}

# walk structs + enums in order
i = 0
while i < len(lines):
    line = lines[i]
    sm = re.match(r'^pub struct (\w+) \{', line)
    em = re.match(r'^pub enum (\w+) \{', line)
    if sm:
        name = sm.group(1)
        end, body = brace_slice(i)
        docs = doc_block_above(i)
        entry = {'official_link': official_of(docs),
                 'struct_attrs': attrs_above(i)}
        sd = clean_doc(docs)
        if sd:
            entry['struct_doc'] = sd
        fields, order = parse_fields(body)
        entry['fields'] = fields
        entry['field_order'] = order
        profile['members'][name] = entry
        profile['file_order'].append(name)
        i = end
        continue
    if em:
        name = em.group(1)
        end, body = brace_slice(i)
        # variants: optional #[serde(rename="x")] then Name[(Type)],
        attrs = []
        variants = []
        for bl in body:
            bs = bl.strip()
            if bs.startswith('#['):
                attrs.append(bs)
                continue
            vm = re.match(r'^(\w+)(?:\((\w+)\))?,?$', bs)
            if vm and bs and not bs.startswith('pub') and vm.group(1) != '}':
                v = {'variant': vm.group(1)}
                if vm.group(2):
                    v['type'] = vm.group(2)
                ren = [a for a in attrs if 'rename' in a]
                if ren:
                    v['rename'] = ren[0]
                variants.append(v)
            if bs != '':
                attrs = [] if vm else attrs
        if name == 'PassportElementErrorKind':
            profile['kind_variants'] = variants
            profile['kind_attrs'] = attrs_above(i)
            profile['kind_enum_name'] = name
        elif name.endswith('Type'):
            profile['type_enums'][name] = {
                'variants': [v['variant'] for v in variants],
                'attrs': attrs_above(i),
            }
            profile.setdefault('type_enum_order', []).append(name)
        i = end
        continue
    i += 1

# impls per member (incl. wrapper)
for name, entry in profile['members'].items():
    impl_m = re.search(r'(?m)^impl ' + re.escape(name) + r' \{', text)
    if not impl_m:
        entry['impl'] = {'setters': {}, 'setter_order': []}
        continue
    start_line = text[:impl_m.start()].count('\n')
    _, body = brace_slice(start_line)
    entry['impl'] = parse_impl(body)

Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print('members:', profile['file_order'])
print('kind variants:', [(v['variant'], v.get('type'), v.get('rename')) for v in profile.get('kind_variants', [])])
print('type enums:', list(profile['type_enums']))
for n, e in profile['members'].items():
    im = e['impl']
    print(n, 'fields:', e['field_order'], 'new:', bool(im.get('new')), 'setters:', im['setter_order'])
