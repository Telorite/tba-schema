#!/usr/bin/env python3
"""Segment extractor for large teloxide type files (message.rs,
update.rs): header uses, then top-level segments in source order.
Struct/enum segments are parsed (fields/variants); impl and free
fn segments are captured verbatim (with preceding docs/comments).

Usage:
  python3 research/p3_extract_segments.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1]
out_path = sys.argv[2]
text = Path(src_path).read_text(encoding='utf-8')
lines = text.split('\n')
# NOTE: prod items may exist AFTER the #[cfg(test)] module
# (message.rs: MediaWidget etc.). Do not truncate; the walker
# skips the test module block explicitly.
prod = text
prod_lines = prod.split('\n')

def clean_doc(raw):
    docs = [l.strip()[3:][1:] if l.strip()[3:].startswith(' ') else l.strip()[3:] for l in raw if l.strip().startswith('///')]
    docs = [d for d in docs if not d.startswith('[The official docs](')]
    while docs and docs[-1] == '':
        docs.pop()
    return '\n'.join(docs)

def brace_end(start_idx):
    depth = 0
    started = False
    in_str = False
    in_raw = None
    esc = False
    block_comment = 0
    for i in range(start_idx, len(prod_lines)):
        # Braceless declaration (const/static/type/mod ...;) ends at ';'.
        if not started and i > start_idx and prod_lines[i].rstrip().endswith(';'):
            return i - 1 if False else i
        if not started and i == start_idx and prod_lines[i].rstrip().endswith(';') and '{' not in prod_lines[i]:
            return i
        line = prod_lines[i]
        j = 0
        while j < len(line):
            ch = line[j]
            nxt = line[j+1] if j + 1 < len(line) else ''
            if block_comment:
                if ch == '/' and nxt == '*':
                    block_comment += 1
                    j += 2
                    continue
                if ch == '*' and nxt == '/':
                    block_comment -= 1
                    j += 2
                    continue
                j += 1
                continue
            if in_raw is not None:
                if ch == '"' and line[j+1:j+1+in_raw] == '#' * in_raw:
                    hashes = in_raw
                    in_raw = None
                    j += 1 + hashes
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
            if ch == 'b' and nxt == 'r' and (j == 0 or not (line[j-1].isalnum() or line[j-1] == '_')):
                hashes = 0
                m = j + 2
                while m < len(line) and line[m] == '#':
                    hashes += 1
                    m += 1
                if m < len(line) and line[m] == '"':
                    in_raw = hashes
                    j = m + 1
                    continue
            if ch == 'r' and (j == 0 or not (line[j-1].isalnum() or line[j-1] == '_')):
                hashes = 0
                m = j + 1
                while m < len(line) and line[m] == '#':
                    hashes += 1
                    m += 1
                if m < len(line) and line[m] == '"':
                    in_raw = hashes
                    j = m + 1
                    continue
            if ch == '/' and nxt == '/':
                break
            if ch == '/' and nxt == '*':
                block_comment += 1
                j += 2
                continue
            if ch == "'":
                # char literal: skip to its closing quote if short form
                rest = line[j:]
                m = re.match(r"'(?:\\.|[^'\\])'", rest)
                if m:
                    j += m.end()
                    continue
                j += 1
                continue
            if ch == '"':
                in_str = True
            elif ch == '{':
                depth += 1
                started = True
            elif ch == '}':
                depth -= 1
                if started and depth == 0:
                    return i
            j += 1
    return len(prod_lines) - 1

def doc_above_in(seg_lines, idx):
    docs = []
    i = idx - 1
    while i >= 0:
        s = seg_lines[i].strip()
        if s.startswith('#['):
            i -= 1
            continue
        if s.startswith('///'):
            docs.append(seg_lines[i])
            i -= 1
            continue
        break
    docs.reverse()
    return docs

def attrs_above_in(seg_lines, idx):
    out = []
    i = idx - 1
    while i >= 0:
        s = seg_lines[i].strip()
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

def parse_fields(body_lines):
    fields = {}
    order = []
    pending_doc, pending_attrs, pending_comments = [], [], []
    pending_blank = False
    field_re = re.compile(r'^\s*(pub\s+)?(\w+)\s*:')
    for line in body_lines:
        s = line.strip()
        fm = field_re.match(line)
        if fm and fm.group(2) not in ('pub',) and not s.startswith('#['):
            fname = fm.group(2)
            rest = line[fm.end():]
            trailing = ''
            if '//' in rest:
                rest, tr = rest.split('//', 1)
                trailing = tr.strip()
            entry = {'type': re.sub(r'\s+', ' ', rest).strip().rstrip(','),
                     'is_pub': fm.group(1) is not None,
                     'blank_before': pending_blank and bool(fields)}
            if pending_doc:
                entry['doc'] = '\n'.join(pending_doc)
            if pending_comments:
                entry['leading_comments'] = '\n'.join(pending_comments)
            if pending_attrs:
                entry['attrs'] = list(pending_attrs)
            if trailing:
                entry['trailing_comment'] = trailing
            fields[fname] = entry
            order.append(fname)
            pending_doc, pending_attrs, pending_comments = [], [], []
            pending_blank = False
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
    trailing = pending_comments + pending_doc
    return fields, order, trailing

def enum_variants(body_lines):
    variants = []
    pending_doc, pending_attrs, pending_comments = [], [], []
    pending_blank = False
    vi = 0
    while vi < len(body_lines):
        s = body_lines[vi].strip()
        if s.startswith('///'):
            pending_doc.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
            vi += 1
            continue
        if s.startswith('//'):
            rest = s[2:]
            pending_comments.append(rest[1:] if rest.startswith(' ') else rest)
            vi += 1
            continue
        if s.startswith('#['):
            pending_attrs.append(s)
            vi += 1
            continue
        vm = re.match(r'^(\w+)\s*(\{(.*)|\(.+\))?,?$', s)
        if vm and vm.group(1) not in ('pub', 'enum'):
            v = {'variant': vm.group(1), 'blank_before': pending_blank and bool(variants)}
            if pending_doc:
                v['doc'] = '\n'.join(pending_doc)
            if pending_comments:
                v['leading_comments'] = '\n'.join(pending_comments)
            if pending_attrs:
                v['attrs'] = list(pending_attrs)
            if s.rstrip(',').endswith('{}'):
                v['brace_empty'] = True
            elif '{' in s and s.rstrip(',').endswith('}'):
                # single-line struct variant: Name { f: T, ... }
                inner_text = s[s.index('{')+1:s.rindex('}')]
                parts = []
                depth = 0
                cur = ''
                for ch in inner_text:
                    if ch in '(<[':
                        depth += 1
                    elif ch in ')>]':
                        depth -= 1
                    if ch == ',' and depth == 0:
                        parts.append(cur.strip() + ',')
                        cur = ''
                    else:
                        cur += ch
                if cur.strip():
                    parts.append(cur.strip())
                ifields, iorder, _trail = parse_fields(parts)
                v['fields'] = ifields
                v['field_order'] = iorder
                v['inline'] = True
            pending_doc, pending_attrs, pending_comments = [], [], []
            pending_blank = False
            if s.endswith('{'):
                inner = []
                depth = s.count('{') - s.count('}')
                vi += 1
                while vi < len(body_lines) and depth > 0:
                    il = body_lines[vi]
                    depth += il.count('{') - il.count('}')
                    if depth == 0:
                        break
                    inner.append(il)
                    vi += 1
                ifields, iorder, _trail = parse_fields(inner)
                v['fields'] = ifields
                v['field_order'] = iorder
            elif vm.group(2) and vm.group(2).startswith('('):
                v['payload'] = vm.group(2)[1:-1] if vm.group(2).endswith(')') else vm.group(2)
            variants.append(v)
            vi += 1
            continue
        if s == '':
            pending_blank = True
            pending_doc = []
        vi += 1
    return variants

profile = {}
header = []
header_blank_after = []
_hi = 0
def _code_part(s):
    return s.split('//')[0].rstrip()

while _hi < len(prod_lines):
    line = prod_lines[_hi]
    if line.startswith('///'):
        break
    if line.startswith('//') and not header:
        # Leading plain comments (SPDX etc.) before any use are
        # skipped, not header chunks. After uses have started, a
        # comment line belongs to the first segment's prefix.
        _hi += 1
        continue
    if not (line.startswith('use ') or line.startswith('pub use ') or line.startswith('#![') or line == ''):
        break
    if line == '' and header:
        header_blank_after.append(len(header) - 1)
        _hi += 1
        continue
    if line.startswith('use ') or line.startswith('pub use ') or line.startswith('#!['):
        chunk = [line.rstrip()]
        while not _code_part(chunk[-1]).endswith(';') and not _code_part(chunk[-1]).endswith(']') and _hi + 1 < len(prod_lines):
            _hi += 1
            chunk.append(prod_lines[_hi].rstrip())
        header.append('\n'.join(chunk))
    _hi += 1
profile['header_uses'] = header
profile['header_blank_after'] = header_blank_after

segments = []
i = _hi
prefix = []
pending_blank = False
TOP = re.compile(r'^(pub struct|pub enum|pub\(crate\) struct|struct|enum|impl|fn|pub fn|pub\(crate\) fn|const|static|macro_rules!|pub type|type|pub mod|mod) ')
while i < len(prod_lines):
    line = prod_lines[i]
    if line.strip() == '':
        if not prefix:
            pending_blank = True
        i += 1
        continue
    ls = line.strip()
    if re.match(r'#\[cfg\(test\)\]\s*(?:pub\s*)?(?:\([^)]*\)\s*)?mod\s+\w+\s*\{', ls):
        # same-line `#[cfg(test)] mod tests { ... }`: skip the block.
        # Anchored match (a `mod` inside a trailing comment must not
        # fire); trailing content after the closing brace on the
        # same line would be silently dropped by line-granular
        # skipping, so fail loudly instead.
        end_line = brace_end(i)
        if end_line == i:
            trailing = line[line.rindex('}') + 1:].strip()
            if trailing and not trailing.startswith('//'):
                raise SystemExit(f'p3_extract_segments: same-line cfg(test) mod with trailing content on line {i + 1} ({trailing!r}); handle manually')
        i = end_line + 1
        prefix = []
        pending_blank = False
        continue
    if ls == '#[cfg(test)]':
        # Skip only when this attr is directly on a `mod` item;
        # cfg(test) on fn/impl/struct is ordinary prefix content.
        j = i + 1
        while j < len(prod_lines) and (prod_lines[j].strip() == '' or prod_lines[j].strip().startswith('#[') or prod_lines[j].strip().startswith('///')):
            j += 1
        if j < len(prod_lines) and re.match(r'(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+\w+', prod_lines[j].strip()):
            i = brace_end(j) + 1
            prefix = []
            pending_blank = False
            continue
        # fall through: treat as prefix line (handled below)
    if ls.startswith('///') or ls.startswith('//') or ls.startswith('#['):
        prefix.append(line.rstrip())
        i += 1
        # multi-line attribute continuation lines belong to the prefix
        if ls.startswith('#['):
            depth = ls.count('(') - ls.count(')')
            while depth > 0 and i < len(prod_lines):
                prefix.append(prod_lines[i].rstrip())
                depth += prod_lines[i].count('(') - prod_lines[i].count(')')
                i += 1
        continue
    cur_prefix = prefix
    prefix = []
    cur_blank = pending_blank
    pending_blank = False
    if line.startswith('pub struct ') or line.startswith('struct '):
        m = re.match(r'^(pub )?struct (\w+)(<[^>]*>)?', line)
        name = m.group(2)
        seg_is_pub = m.group(1) is not None
        seg_lifetime = m.group(3) or ''
        if line.rstrip().endswith(';'):
            # tuple/newtype struct is NOT handled here (flag verbatim)
            segments.append({'kind': 'raw', 'name': name, 'prefix': cur_prefix, 'blank_before': cur_blank, 'text': line.rstrip()})
            i += 1
            continue
        if re.match(r'^(pub )?struct \w+(<[^>]*>)?\s*\(', line):
            raise SystemExit(f'p3_extract_segments: multi-line tuple struct {name} at line {i + 1} is not supported by the segment parser; handle manually')
        end = brace_end(i)
        body = prod_lines[i:end+1]
        docs = doc_above_in(prod_lines, i)
        off = ''
        for d in docs:
            s = d.strip()[3:].strip()
            if s.startswith('[The official docs]('):
                off = s[s.index('(')+1:s.rindex(')')].rstrip('.')
        fields, order, trailing = parse_fields(body)
        segments.append({'kind': 'struct', 'name': name, 'prefix': cur_prefix, 'blank_before': cur_blank, 'is_pub': seg_is_pub, 'lifetime': seg_lifetime, 'official_link': off,
                         'trailing_comments': trailing,
                         'struct_doc': clean_doc(docs),
                         'struct_attrs': attrs_above_in(prod_lines, i),
                         'fields': fields, 'field_order': order})
        i = end + 1
        continue
    if line.startswith('pub enum ') or line.startswith('enum '):
        m = re.match(r'^(pub )?enum (\w+)', line)
        name = m.group(2)
        seg_is_pub = m.group(1) is not None
        end = brace_end(i)
        body = prod_lines[i:end+1]
        segments.append({'kind': 'enum', 'name': name, 'prefix': cur_prefix, 'blank_before': cur_blank, 'is_pub': seg_is_pub,
                         'doc': clean_doc(doc_above_in(prod_lines, i)),
                         'attrs': attrs_above_in(prod_lines, i),
                         'variants': enum_variants(body)})
        i = end + 1
        continue
    if TOP.match(line):
        end = brace_end(i)
        segments.append({'kind': 'raw', 'name': line.strip().split('(')[0].split()[0], 'prefix': cur_prefix, 'blank_before': cur_blank, 'text': '\n'.join(prod_lines[i:end+1])})
        i = end + 1
        continue
    # unknown top-level line: capture verbatim single block if brace-balanced else line
    if '{' in line:
        end = brace_end(i)
        segments.append({'kind': 'raw', 'name': 'unknown', 'prefix': cur_prefix, 'blank_before': cur_blank, 'text': '\n'.join(prod_lines[i:end+1])})
        i = end + 1
    else:
        segments.append({'kind': 'raw', 'name': 'line', 'prefix': cur_prefix, 'blank_before': cur_blank, 'text': line.rstrip()})
        i += 1

profile['segments'] = segments
Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
from collections import Counter
print('segments:', len(segments), Counter(s['kind'] for s in segments))
print('first:', [(s['kind'], s.get('name')) for s in segments[:6]])
