#!/usr/bin/env python3
"""Extract the ResponseParameters profile from teloxide's
`types/response_parameters.rs`.

Usage:
  python3 research/p3_extract_response_params.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/response_parameters.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-response-params-profile.json'
text = Path(src_path).read_text(encoding='utf-8')
lines = text.split('\n')
prod = text.rsplit('\n#[cfg(test)]', 1)[0]

def clean_doc(raw):
    docs = [l.strip()[3:][1:] if l.strip()[3:].startswith(' ') else l.strip()[3:] for l in raw]
    docs = [d for d in docs if not d.startswith('[The official docs](')]
    while docs and docs[-1] == '':
        docs.pop()
    return '\n'.join(docs)

m = re.search(r'(?m)^pub enum (\w+) \{', prod)
assert m
start = prod[:m.start()].count('\n')
docs = []
i = start - 1
while i >= 0 and lines[i].strip().startswith('#['):
    i -= 1
while i >= 0 and lines[i].strip().startswith('///'):
    docs.append(lines[i])
    i -= 1
docs.reverse()
attrs = []
j = start - 1
while j >= 0 and lines[j].strip().startswith('#['):
    attrs.append(lines[j].strip())
    j -= 1
attrs.reverse()

variants = []
pending = []
for line in lines[start+1:]:
    s = line.strip()
    if s.startswith('///'):
        pending.append(s[3:][1:] if s[3:].startswith(' ') else s[3:])
        continue
    vm = re.match(r'^(\w+)\((.+)\),?$', s)
    if vm:
        v = {'variant': vm.group(1), 'payload': vm.group(2)}
        if pending:
            v['doc'] = '\n'.join(pending)
        variants.append(v)
        pending = []
    elif s == '}':
        break
    elif s == '':
        pending = []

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

profile = {'enum_name': m.group(1), 'enum_doc': clean_doc(docs),
           'official_link': '',
           'attrs': attrs, 'variants': variants, 'header_uses': header,
           'header_blank_after': header_blank_after}
for d in docs:
    s = d.strip()[3:].strip()
    if s.startswith('[The official docs]('):
        profile['official_link'] = s[s.index('(')+1:s.rindex(')')].rstrip('.')
Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print(m.group(1), [(v['variant'], v['payload']) for v in variants])
