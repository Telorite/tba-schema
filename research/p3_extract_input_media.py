#!/usr/bin/env python3
"""Extract the InputMedia object profile from teloxide's
hand-written `types/input_media.rs` (at the parity fork commit).

Captures, per type in file order:
  - kind: "wire" (input_media_wire! macro invocation) or "plain"
  - struct_attrs (verbatim lines above the definition)
  - struct_doc (verbatim doc text, official-docs line stripped)
  - official_link (as written, possibly wrong — preserved verbatim)
  - fields: name -> {type, wire_type?, attrs, doc, leading_comments,
    trailing_comment}
  - setters: {field: {const_fn, param_name, doc}}
  - new_params: ordered parameter names of new()
  - (non-setter pub fns have no assignment; the generator rejects
    them loudly rather than inventing bodies)
  - file_fields: InputFile-typed field names in copy/move order
Plus the InputMedia enum variant order.

Usage:
  python3 research/p3_extract_input_media.py [input_media_rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/input_media.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-input-media-profile.json'
text = Path(src_path).read_text(encoding='utf-8')
lines = text.split('\n')

def clean_doc(raw_lines):
    docs = [l.strip()[3:][1:] if l.strip()[3:].startswith(' ') else l.strip()[3:] for l in raw_lines]
    # Remove the official-docs line wherever it appears; the
    # generator re-emits it (last) from official_link.
    docs = [d for d in docs if not d.startswith('[The official docs](')]
    while docs and docs[-1] == '':
        docs.pop()
    return '\n'.join(docs)

def doc_block_above(idx):
    """Collect /// lines above lines[idx], skipping #[...] lines."""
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

def parse_fields(body_lines):
    """Parse field entries from a struct/macro body (list of raw lines)."""
    fields = {}
    pending_doc, pending_attrs, pending_comments = [], [], []
    pending_blank = False
    field_re = re.compile(r'^\s*pub\s+(?:r#)?(\w+)\s*:')
    i = 0
    while i < len(body_lines):
        line = body_lines[i]
        s = line.strip()
        fm = field_re.match(line)
        if fm:
            fname = fm.group(1)
            rest = line[fm.end():]
            trailing = ''
            if '//' in rest:
                rest, trailing = rest.split('//', 1)
                trailing = trailing.strip()
            # type may span lines until comma at depth 0
            ty = rest
            depth = ty.count('<') - ty.count('>')
            j = i
            while (depth > 0 or ',' not in ty) and j + 1 < len(body_lines):
                j += 1
                nl = body_lines[j]
                if '//' in nl and not trailing:
                    trailing = nl.split('//', 1)[1].strip()
                    nl = nl.split('//')[0]
                ty += '\n' + nl
                depth += nl.count('<') - nl.count('>')
                if depth <= 0 and ',' in nl:
                    break
            ty = re.sub(r'\s+', ' ', ty).strip().rstrip(',')
            entry = {'type': ty}
            if '=>' in ty:
                lhs, rhs = ty.split('=>', 1)
                entry['type'] = lhs.strip()
                entry['wire_type'] = rhs.strip().rstrip(',')
            if pending_doc:
                entry['doc'] = '\n'.join(pending_doc)
            if pending_attrs:
                entry['attrs'] = list(pending_attrs)
            if pending_comments:
                entry['leading_comments'] = '\n'.join(pending_comments)
            if trailing:
                entry['trailing_comment'] = trailing
            entry['blank_before'] = pending_blank and bool(fields)
            fields[fname] = entry
            pending_doc, pending_attrs, pending_comments = [], [], []
            pending_blank = False
            i = j + 1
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
        i += 1
    return fields

def brace_slice(start_idx):
    """Return (end_idx_exclusive, body_lines) for the brace block
    starting at/after start_idx line containing '{'. Braces inside
    string/char literals and line/block comments are ignored."""
    depth = 0
    started = False
    in_str = False
    in_char = False
    in_line_comment = False
    in_block_comment = 0
    esc = False
    for i in range(start_idx, len(lines)):
        line = lines[i]
        in_line_comment = False
        j = 0
        while j < len(line):
            ch = line[j]
            nxt = line[j+1] if j + 1 < len(line) else ''
            if in_line_comment:
                break
            if in_block_comment:
                if ch == '*' and nxt == '/':
                    in_block_comment -= 1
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
            if in_char:
                if esc:
                    esc = False
                elif ch == '\\':
                    esc = True
                elif ch == "'":
                    in_char = False
                j += 1
                continue
            if ch == '/' and nxt == '/':
                in_line_comment = True
                break
            if ch == '/' and nxt == '*':
                in_block_comment += 1
                j += 2
                continue
            if ch == '"':
                in_str = True
            elif ch == "'" and j > 0 and (line[j-1].isalnum() or line[j-1] == '_'):
                pass  # lifetime/label, not a char literal
            elif ch == "'" and re.match(r"'(\\.|[^'\\])'", line[j:j+4]):
                in_char = True
            elif ch == '{':
                depth += 1
                started = True
            elif ch == '}':
                depth -= 1
                if started and depth == 0:
                    return i + 1, lines[start_idx:i+1]
            j += 1
    return len(lines), lines[start_idx:]

# enum variants in order
enum_m = re.search(r'pub enum InputMedia \{([^}]*)\}', text, re.S)
variants = re.findall(r'^\s+(\w+)\(InputMedia(\w+)\)', enum_m.group(1), re.M) if enum_m else []

profile = {'enum_variants': [{'variant': v, 'type': 'InputMedia' + t} for v, t in variants], 'types': {}}

# walk top-level items in order
i = 0
order = []
while i < len(lines):
    line = lines[i]
    wm = re.match(r'^\s*pub struct (\w+) => (\w+) \{', line)
    pm = re.match(r'^pub struct (\w+) \{', line)
    if wm:
        name = wm.group(1)
        end, body = brace_slice(i)
        # macro invocation ends with an extra closing brace line for the macro
        fields = parse_fields(body)
        docs = doc_block_above(i)
        entry = {
            'kind': 'wire',
            'wire_name': wm.group(2),
            'official_link': official_of(docs),
            'fields': fields,
        }
        sd = clean_doc(docs)
        if sd:
            entry['struct_doc'] = sd
        attrs = attrs_above(i)
        if attrs:
            entry['struct_attrs'] = attrs
        profile['types'][name] = entry
        order.append(name)
        i = end
        continue
    if pm:
        name = pm.group(1)
        end, body = brace_slice(i)
        fields = parse_fields(body)
        docs = doc_block_above(i)
        entry = {
            'kind': 'plain',
            'official_link': official_of(docs),
            'fields': fields,
        }
        sd = clean_doc(docs)
        if sd:
            entry['struct_doc'] = sd
        attrs = attrs_above(i)
        if attrs:
            entry['struct_attrs'] = attrs
        profile['types'][name] = entry
        order.append(name)
        i = end
        continue
    i += 1
profile['file_order'] = order
# field order from in-memory insertion order (source order);
# the JSON dump sorts map keys, so the order travels explicitly.
for _n in order:
    profile['types'][_n]['field_order'] = list(profile['types'][_n]['fields'].keys())

# InputFileLike impl order for member types (excluding the enum itself)
profile['file_like_order'] = re.findall(r'impl InputFileLike for (InputMedia\w+) \{', text)

# enum InputFileLike: per-variant direct field copy_into/move_into fields
enum_like_m = re.search(r'impl InputFileLike for InputMedia \{', text)
profile['enum_file_fields'] = {}
profile['enum_file_fields_move'] = {}
if enum_like_m:
    _s = text[:enum_like_m.start()].count('\n')
    _, _body = brace_slice(_s)
    _var = None
    _mode = 'copy'
    for _line in _body:
        if 'fn move_into' in _line:
            _mode = 'move'
            _var = None
        _target = profile['enum_file_fields_move'] if _mode == 'move' else profile['enum_file_fields']
        _verb = 'move_into' if _mode == 'move' else 'copy_into'
        _vm2 = re.match(r'\s*Self::(\w+)\(media\) =>', _line)
        if _vm2:
            _var = _vm2.group(1)
            _target.setdefault(_var, [])
            _rest = _line[_vm2.end():]
            _found = [m.group(1) for m in re.finditer(r'media\.(\w+)\.' + _verb, _rest)]
            if _found:
                _target[_var].extend(_found)
            elif '.' + _verb in _rest:
                # single-field arm: `media.copy_into(...)` on `Self` itself
                _target[_var].append('media')
            continue
        if _var:
            for _mm in re.finditer(r'media\.(\w+)\.' + _verb, _line):
                _target[_var].append(_mm.group(1))

# enum doc + official link
em = re.search(r'(?m)^pub enum InputMedia \{', text)
if em:
    edocs = doc_block_above(text[:em.start()].count('\n'))
    profile['enum_official_link'] = official_of(edocs)
    ed = clean_doc(list(edocs))
    if ed:
        profile['enum_doc'] = ed

# impl blocks: setters/new/extra + InputFileLike file fields
for name, entry in profile['types'].items():
    # plain types without impl: skip silently
    impl_m = re.search(r'(?m)^impl ' + re.escape(name) + r' \{', text)
    entry['setters'] = {}
    if not impl_m:
        continue
    # impl slice (brace-bounded: a new() is never borrowed from
    # the next type's impl)
    start_line = text[:impl_m.start()].count('\n')
    end_idx, body = brace_slice(start_line)
    impl_lines = body
    impl_text = '\n'.join(impl_lines)
    # new(): params (names AND types, depth-aware split) + init
    nm = re.search(r'pub (const )?fn new\(', impl_text)
    if nm:
        entry['new_const'] = bool(nm.group(1))
        p_open = impl_text.index('(', nm.start())
        depth = 0
        p_close = None
        for k in range(p_open, len(impl_text)):
            if impl_text[k] in '(<[':
                depth += 1
            elif impl_text[k] in ')>]':
                depth -= 1
                if depth == 0:
                    p_close = k
                    break
        sig = impl_text[p_open+1:p_close]
        parts = []
        depth = 0
        cur = ''
        for ch in sig:
            if ch in '(<[':
                depth += 1
            elif ch in ')>]':
                depth -= 1
            if ch == ',' and depth == 0:
                parts.append(cur.strip())
                cur = ''
            else:
                cur += ch
        if cur.strip():
            parts.append(cur.strip())
        entry['new_params'] = [p.split(':')[0].strip() for p in parts if p]
        entry['new_param_types'] = {
            p.split(':')[0].strip(): re.sub(r'\s+', ' ', p.split(':', 1)[1]).strip()
            for p in parts if ':' in p
        }
        self_m2 = re.search(r'\{\s*Self\s*\{', impl_text[nm.start():])
        if self_m2:
            self_pos = impl_text.index('Self', nm.start() + self_m2.start())
            brace = impl_text.index('{', self_pos)
            depth = 0
            init_end = None
            for k in range(brace, len(impl_text)):
                if impl_text[k] == '{':
                    depth += 1
                elif impl_text[k] == '}':
                    depth -= 1
                    if depth == 0:
                        init_end = k
                        break
            if init_end is not None:
                block = impl_text[brace+1:init_end]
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
                order = []
                init_entries = []
                for e in entries:
                    mm = re.match(r'(\w+)(?::\s*(.+))?$', e.strip(), re.S)
                    if mm and mm.group(1) != 'Self':
                        order.append(mm.group(1))
                        ent = {'field': mm.group(1)}
                        if mm.group(2) is not None:
                            ent['expr'] = re.sub(r'\s+', ' ', mm.group(2)).strip()
                        init_entries.append(ent)
                if order:
                    entry['new_init_order'] = order
                    entry['new_init'] = init_entries
    # setters + extras: capture signature generics/params/where,
    # the single assignment expression in the body, and order.
    entry['setter_order'] = []
    pending_doc, pending_attrs = [], []
    fn_re = re.compile(r'^\s*pub (const )?fn (\w+)')
    idx = 0
    while idx < len(impl_lines):
        line = impl_lines[idx]
        s = line.strip()
        fm = fn_re.match(line)
        if fm:
            fname = fm.group(2)
            if fname == 'new':
                pending_doc, pending_attrs = [], []
                idx += 1
                continue
            # collect signature lines until the body '{'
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
            # body lines until matching close (impl-level indent 4)
            body_lines = []
            # find brace depth from brace_line
            depth = 0
            started = False
            k = brace_line
            while k < len(impl_lines):
                for ch in impl_lines[k]:
                    if ch == '{':
                        depth += 1
                        started = True
                    elif ch == '}':
                        depth -= 1
                if started and depth == 0:
                    break
                if k > brace_line:
                    body_lines.append(impl_lines[k])
                k += 1
            assigns = []
            for bl in body_lines:
                am = re.match(r'\s*self\.(\w+)\s*=\s*(.+?);?\s*$', bl)
                if am:
                    assigns.append({'field': am.group(1), 'expr': am.group(2).rstrip(';')})
            # balanced generics: fn name< ... > with nested <>
            gen_text = None
            gm = re.search(r'fn \w+<', sig_flat)
            if gm:
                depth = 0
                for kk in range(gm.end() - 1, len(sig_flat)):
                    if sig_flat[kk] == '<':
                        depth += 1
                    elif sig_flat[kk] == '>':
                        depth -= 1
                        if depth == 0:
                            gen_text = sig_flat[gm.end():kk].strip()
                            break
            # depth-aware parameter scan
            param_name, param_type, no_param = 'val', '', False
            p_open = sig_flat.rfind('(', 0, sig_flat.find('-> ') if '-> ' in sig_flat else len(sig_flat))
            # the parameter list is the first '(' group after fn name/generics
            p_open = sig_flat.index('(', gm.start() if gm else 0)
            depth = 0
            p_close = None
            for kk in range(p_open, len(sig_flat)):
                if sig_flat[kk] in '(<[':
                    depth += 1
                elif sig_flat[kk] in ')>]':
                    depth -= 1
                    if depth == 0:
                        p_close = kk
                        break
            plist = sig_flat[p_open+1:p_close].strip()
            if plist == 'mut self':
                no_param = True
            elif plist.startswith('mut self,'):
                rest = plist[len('mut self,'):].strip()
                if ':' in rest:
                    param_name, param_type = rest.split(':', 1)
                    param_name = param_name.strip()
                    param_type = param_type.strip()
            where_m = re.search(r'\bwhere\s+(.+?)\s*\{\s*$', sig_flat)
            st = {
                'const_fn': bool(fm.group(1)),
                'must_use': any('must_use' in a for a in pending_attrs),
                'no_param': no_param,
                'param_name': param_name,
                'param_type': param_type,
            }
            if gen_text:
                st['generics'] = gen_text
            if where_m:
                st['where_clause'] = where_m.group(1).strip().rstrip(',')
            if assigns:
                st['assigns'] = assigns
                st['assign_field'] = assigns[0]['field']
                st['assign_expr'] = assigns[0]['expr']
            entry['setters'][fname] = st
            entry['setter_order'].append(fname)
            if pending_doc:
                entry['setters'][fname]['doc'] = '\n'.join(pending_doc)
            pending_doc, pending_attrs = [], []
            idx = k + 1
            continue
        if s.startswith('///'):
            pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
        elif s.startswith('#['):
            pending_attrs.append(s)
        elif s == '':
            pending_doc, pending_attrs = [], []
        idx += 1
    # InputFileLike file fields in copy_into order
    like_m = re.search(r'impl InputFileLike for ' + re.escape(name) + r' \{', text)
    if like_m:
        like_start = text[:like_m.start()].count('\n')
        _, like_body = brace_slice(like_start)
        copy_fields = []
        move_fields = []
        _mode = None
        for line in like_body:
            if 'fn copy_into' in line:
                _mode = 'copy'
                continue
            if re.match(r'^\s*fn move_into', line):
                _mode = 'move'
                continue
            if _mode == 'copy':
                for mm in re.finditer(r'self\.(\w+)\.copy_into', line):
                    copy_fields.append(mm.group(1))
            elif _mode == 'move':
                for mm in re.finditer(r'self\.(\w+)\.move_into', line):
                    move_fields.append(mm.group(1))
        entry['file_fields'] = copy_fields
        entry['file_fields_move'] = move_fields

# From<InputMedia> arm order and files()/files_mut() match order
from_m = re.search(r'impl From<InputMedia> for InputFile \{(.*?)\n\}', text, re.S)
profile['from_arm_order'] = re.findall(r'InputMedia::(\w+)\(', from_m.group(1)) if from_m else []
files_m = re.search(r'impl InputMedia \{(.*?)\n\}\n', text, re.S)
profile['files_match_order'] = []
if files_m:
    seen = []
    for _v in re.findall(r'Self::(\w+)\(media\)', files_m.group(1)):
        if _v not in seen:
            seen.append(_v)
    profile['files_match_order'] = seen

Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print(f"types: {len(profile['types'])} order={profile['file_order']}")
print('enum:', profile['enum_variants'])
for n, e in profile['types'].items():
    print(n, e['kind'], 'fields:', list(e['fields']), 'setters:', list(e.get('setters', {})), 'file_fields:', e.get('file_fields'))
