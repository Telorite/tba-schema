#!/usr/bin/env python3
"""Extract the PollType enum profile from teloxide's
`types/poll_type.rs`: attrs and variant names.

Usage:
  python3 research/p3_extract_poll_type_enum.py [rs_path] [out.json]
"""
import json, re, sys
from pathlib import Path

src_path = sys.argv[1] if len(sys.argv) > 1 else 'crates/teloxide-core/src/types/poll_type.rs'
out_path = sys.argv[2] if len(sys.argv) > 2 else 'tests/fixtures/teloxide-poll-type-enum-profile.json'
text = Path(src_path).read_text(encoding='utf-8')
lines = text.split('\n')

m = re.search(r'(?m)^pub enum (\w+) \{', text)
assert m
start = text[:m.start()].count('\n')
attrs = []
i = start - 1
while i >= 0 and lines[i].strip().startswith('#['):
    attrs.append(lines[i].strip())
    i -= 1
attrs.reverse()
variants = []
for line in lines[start+1:]:
    vm = re.match(r'^\s*(\w+),?$', line)
    if vm:
        variants.append(vm.group(1))
    elif line.strip() == '}':
        break

profile = {'enum_name': m.group(1), 'attrs': attrs, 'variants': variants}
Path(out_path).write_text(json.dumps(profile, indent=1, sort_keys=True) + '\n')
print(m.group(1), variants, attrs)
