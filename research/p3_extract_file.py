#!/usr/bin/env python3
"""Extract the File/FileMeta profile from teloxide's hand-written
`types/file.rs`: File struct, custom Deserialize slot mapping,
FileDownloadPathError, download_path doc, FileId/FileUniqueId
newtypes, FileMeta fields, Deref doc.

Usage:
  python3 research/p3_extract_file.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/file.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-file-profile.json'
text = Path(src_path).read_text(encoding='utf-8')
lines = text.split('\n')
prod_text = text.rsplit('\n#[cfg(test)]', 1)[0]

def clean_doc(raw):
    # Official-docs line stays IN the doc text for this family
    # (File's doc has a link-definition paragraph after it); the
    # generator emits docs verbatim and validates the link.
    docs = [l.strip()[3:][1:] if l.strip()[3:].startswith(' ') else l.strip()[3:] for l in raw]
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
            # Inside a multi-line #[derive( ... )] walked upward:
            # collect lines until the #[derive( head.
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
            depth = s.count('(') - s.count(')')
            chunk = [s]
            while depth > 0 and i - 1 >= 0:
                i -= 1
                cont = lines[i]
                chunk.insert(0, cont.rstrip())
                depth += cont.count('(') - cont.count(')')
            out.append('\n'.join(chunk))
            i -= 1
            continue
        if s.startswith('///'):
            i -= 1
            continue
        break
    out.reverse()
    # Join multi-line derive chunks (collected line-by-line above)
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

def parse_struct_fields(body_lines):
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
            assert rest.rstrip().endswith(','), \
                f'multi-line field type unsupported (capture would truncate): {line!r}'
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
    m = re.search(pattern, prod_text)
    assert m, f'not found: {pattern}'
    start = prod_text[:m.start()].count('\n')
    end, body = brace_slice(start)
    return m, start, end, body

profile = {}

# --- File struct ---
m, start, end, body = find_block(r'(?m)^pub struct File \{')
docs = doc_above(start)
fields, order = parse_struct_fields(body)
profile['file'] = {'official_link': official_of(docs),
                   'struct_doc': clean_doc(docs), 'struct_attrs': attrs_above(start),
                   'fields': fields, 'field_order': order}

# --- Deserialize slot mapping ---
slots = []
for arm in re.finditer(r'"(\w+)"\s*=>\s*read_once!\((\w+),\s*"(\w+)"\)', prod_text):
    assert arm.group(1) == arm.group(3)
    slots.append({'wire': arm.group(1), 'slot': arm.group(2)})
profile['deserialize_slots'] = slots
# required vs optional is derived by the generator from the
# contract (required fields -> missing_field, optional -> flatten)

# --- FileDownloadPathError ---
m, start, end, body = find_block(r'(?m)^pub enum FileDownloadPathError \{')
docs = doc_above(start)
variants = []
pending_doc, pending_attrs = [], []
for line in body:
    s = line.strip()
    if s.startswith('///'):
        pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
    elif s.startswith('#['):
        pending_attrs.append(s)
    elif re.match(r'^\w+,$', s):
        v = {'variant': s.rstrip(',')}
        if pending_doc:
            v['doc'] = '\n'.join(pending_doc)
        if pending_attrs:
            v['attrs'] = list(pending_attrs)
        variants.append(v)
        pending_doc, pending_attrs = [], []
    elif s.startswith('pub enum'):
        pending_doc, pending_attrs = [], []
profile['download_error'] = {'official_link': official_of(docs),
                             'struct_doc': clean_doc(docs),
                             'struct_attrs': attrs_above(start),
                             'variants': variants}

# --- download_path doc ---
dm = re.search(r'(?m)^    pub fn download_path\(.*?\)', prod_text)
assert dm
dstart = prod_text[:dm.start()].count('\n')
profile['download_path_doc'] = clean_doc(doc_above(dstart))
# the doc sits above `pub fn` inside impl; doc_above works on line idx:
# (first doc line is at dstart-? handled by walk)

# --- newtypes FileId / FileUniqueId ---
newtypes = {}
for name in ('FileId', 'FileUniqueId'):
    m = re.search(r'(?m)^pub struct ' + name + r'\(pub String\);', prod_text)
    assert m, name
    st = prod_text[:m.start()].count('\n')
    docs = doc_above(st)
    newtypes[name] = {'official_link': official_of(docs),
                      'struct_doc': clean_doc(docs),
                      'struct_attrs': attrs_above(st)}
profile['newtypes'] = newtypes

# --- FileMeta ---
m, start, end, body = find_block(r'(?m)^pub struct FileMeta \{')
docs = doc_above(start)
fields, order = parse_struct_fields(body)
profile['file_meta'] = {'official_link': official_of(docs),
                        'struct_doc': clean_doc(docs),
                        'struct_attrs': attrs_above(start),
                        'fields': fields, 'field_order': order}

# --- Deref doc ---
m = re.search(r'(?m)^impl Deref for File \{', prod_text)
dstart = prod_text[:m.start()].count('\n')
profile['deref_doc'] = clean_doc(doc_above(dstart))

Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print('file fields:', profile['file']['field_order'])
print('slots:', slots)
print('error variants:', [v['variant'] for v in variants])
print('meta fields:', profile['file_meta']['field_order'])
print('newtypes:', list(newtypes))
