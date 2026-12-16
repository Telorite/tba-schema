#!/usr/bin/env python3
"""Extract object-profile entries for flatten-FileMeta types
(Document, Video, Audio, Voice, Animation, PhotoSize) from
teloxide's single-struct type files, and merge them into
tests/fixtures/teloxide-object-profile.json.

Each teloxide file is one plain struct: a #[serde(flatten)]
`pub file: FileMeta` field plus own fields (teloxide types).
No impl blocks. Entries carry struct_doc/field_docs/field_attrs
verbatim and the flatten spec; setters/new_generics="none".

Usage:
  python3 research/p3_extract_flatten.py [types_dir] [profile.json]
"""
import json, re, sys
from pathlib import Path

types_dir = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types'
profile_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-object-profile.json'

TARGETS = {
    'Document': 'document.rs',
    'Video': 'video.rs',
    'Audio': 'audio.rs',
    'Voice': 'voice.rs',
    'Animation': 'animation.rs',
    'PhotoSize': 'photo_size.rs',
    'VideoNote': 'video_note.rs',
    'PassportFile': 'passport_file.rs',
}
# Plain single-struct types (no discriminator, no flatten FileMeta).
PLAIN_TARGETS = {
    'ForumTopic': 'forum_topic.rs',
    'VideoChatEnded': 'video_chat_ended.rs',
}
# Plain targets whose impl carries only captured getters.
GETTER_TARGETS = {'VideoChatEnded'}
TARGETS.update(PLAIN_TARGETS)
# Verbatim external use lines per type (from the teloxide file header).
EXTERNAL_USES = {
    'PassportFile': ['use chrono::{DateTime, Utc};', 'use derive_more::Deref;'],
}
META_WIRES = ('file_id', 'file_unique_id', 'file_size')

def clean_doc(raw):
    docs = [l.strip()[3:][1:] if l.strip()[3:].startswith(' ') else l.strip()[3:] for l in raw]
    docs = [d for d in docs if not d.startswith('[The official docs](')]
    while docs and docs[-1] == '':
        docs.pop()
    return '\n'.join(docs)

def doc_above(lines, idx):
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

def attrs_above(lines, idx):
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

def brace_slice(lines, start_idx):
    depth = 0
    started = False
    in_str = False
    esc = False
    for i in range(start_idx, len(lines)):
        line = lines[i]
        j = 0
        while j < len(line):
            ch = line[j]
            nxt = line[j+1] if j + 1 < len(line) else ''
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
                if started and depth == 0:
                    return i + 1, lines[start_idx:i+1]
            j += 1
    return len(lines), lines[start_idx:]

def parse_fields(body_lines):
    fields = {}
    order = []
    pending_doc, pending_attrs = [], []
    field_re = re.compile(r'^\s*(pub\s+)?(\w+)\s*:')
    for line in body_lines:
        s = line.strip()
        fm = field_re.match(line)
        if fm and fm.group(2) not in ('pub',):
            is_pub = fm.group(1) is not None
            fname = fm.group(2)
            rest = line[fm.end():]
            if '//' in rest:
                rest = rest.split('//')[0]
            assert rest.rstrip().endswith(','), f'multi-line field type: {line!r}'
            entry = {'type': re.sub(r'\s+', ' ', rest).strip().rstrip(','), 'pub': is_pub}
            if pending_doc:
                entry['doc'] = '\n'.join(pending_doc)
            if pending_attrs:
                entry['attrs'] = list(pending_attrs)
            fields[fname] = entry
            order.append(fname)
            pending_doc, pending_attrs = [], []
            continue
        if s.startswith('///'):
            pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
        elif s.startswith('#['):
            pending_attrs.append(s)
        elif s == '':
            pending_doc, pending_attrs = [], []
    return fields, order

profile = json.loads(Path(profile_path).read_text())
for name, fname in TARGETS.items():
    text = (Path(types_dir) / fname).read_text(encoding='utf-8')
    lines = text.split('\n')
    prod = text.rsplit('\n#[cfg(test)]', 1)[0]
    if name not in GETTER_TARGETS:
        assert re.search(r'(?m)^impl ' + name + r' \{', prod) is None, \
            f'{name}: unexpected impl block in {fname} (extractor assumes plain struct)'
    m = re.search(r'(?m)^pub struct ' + name + r' \{', text)
    assert m, f'{name}: struct not found in {fname}'
    start = text[:m.start()].count('\n')
    _, body = brace_slice(lines, start)
    docs = doc_above(lines, start)
    fields, order = parse_fields(body)
    is_plain = name in PLAIN_TARGETS
    if is_plain:
        assert 'file' not in fields, f'{name}: plain target unexpectedly has file field'
        flatten_attrs = []
    else:
        assert 'file' in fields and fields['file']['type'] == 'FileMeta', \
            f'{name}: first field must be flatten FileMeta, got {order}'
        assert order[0] == 'file', \
            f'{name}: flatten field must be first in teloxide order, got {order}'
        flatten_attrs = fields['file'].get('attrs', [])
        assert '#[serde(flatten)]' in flatten_attrs, f'{name}: file field lacks flatten attr'
        assert len(order) >= 2, f'{name}: expected own fields besides file'

    entry = {
        'file': fname,
        'fields': {fn: fields[fn]['type'] for fn in order if fn != 'file'},
        'struct_attrs': attrs_above(lines, start),
        'official_link': official_of(docs),
        'new_generics': 'none',
    }
    if not is_plain:
        entry['flatten_file_meta'] = {
            'field_name': 'file',
            'type': 'FileMeta',
            'attrs': flatten_attrs,
        }
    sd = clean_doc(docs)
    # If non-empty doc lines follow the official-docs line (e.g.
    # Document's link definitions), keep the official line inside
    # struct_doc verbatim and suppress the generator's append.
    doc_texts = [d.strip()[3:] for d in docs]
    off_idx = next(
        (i for i, d in enumerate(doc_texts) if d.strip().startswith('[The official docs](')),
        None,
    )
    if off_idx is not None and any(d.strip() for d in doc_texts[off_idx + 1:]):
        full = [
            d.strip()[3:][1:] if d.strip()[3:].startswith(' ') else d.strip()[3:]
            for d in docs
        ]
        while full and full[-1] == '':
            full.pop()
        entry['struct_doc'] = '\n'.join(full)
        entry['official_link'] = ''
    elif sd:
        entry['struct_doc'] = sd
    if not is_plain and fields['file'].get('doc'):
        entry['flatten_file_meta']['doc'] = fields['file']['doc']
    field_docs = {fn: fields[fn]['doc'] for fn in order if fn != 'file' and 'doc' in fields[fn]}
    if field_docs:
        entry['field_docs'] = field_docs
    field_attrs = {fn: fields[fn]['attrs'] for fn in order if fn != 'file' and 'attrs' in fields[fn]}
    if field_attrs:
        entry['field_attrs'] = field_attrs
    # Wire rename -> teloxide field name (contract key is the wire name).
    renames = {}
    for fn in order:
        if fn == 'file':
            continue
        wire = fn
        for a in fields[fn].get('attrs', []):
            m = re.search(r'rename\s*=\s*"([^"]*)"', a)
            if m:
                wire = m.group(1)
        if wire != fn:
            renames[wire] = fn
    if renames:
        entry['field_renames'] = renames
    if name in EXTERNAL_USES:
        entry['external_uses'] = EXTERNAL_USES[name]
    private = [fn for fn in order if not fields[fn].get('pub', True)]
    if private:
        assert name in GETTER_TARGETS, f'{name}: private fields without getter capture'
        entry['private_fields'] = private
        getters = {}
        pending_doc = []
        for line in prod.split('\n'):
            s = line.strip()
            if s.startswith('///'):
                pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
            gm = re.match(r'pub (const )?fn (\w+)\(&self\)\s*->\s*(\S+)', s)
            if gm:
                gname = gm.group(2)
                assert gname in private, f'{name}: getter {gname} is not a private field'
                g = {'name': gname, 'const_fn': bool(gm.group(1)),
                     'ret_ty': gm.group(3).rstrip('{').strip()}
                if pending_doc:
                    g['doc'] = '\n'.join(pending_doc)
                getters[gname] = g
                pending_doc = []
            elif s == '':
                pending_doc = []
        assert set(getters) == set(private), \
            f'{name}: getters {sorted(getters)} != private fields {private}'
        entry['getters'] = getters
    profile['objects'][name] = entry
    print(name, 'fields:', [f for f in order if f != 'file'])

Path(profile_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print('total objects:', len(profile['objects']))
