"""Which libraries ronin.exe needs at once. All of them must come with Windows itself."""
import re, sys
b = open(sys.argv[1], 'rb').read()
l = sorted({m.decode().lower() for m in re.findall(rb'[A-Za-z0-9_\-\.]{3,60}\.dll(?=\0)', b, re.I)})
bad = [x for x in l if re.match(r'(vcruntime|msvcp|msvcr|concrt|ucrtbased|libgcc|libstdc)', x)]
print(', '.join(l)); print('BAD ' + ', '.join(bad) if bad else 'ok  nothing to install first')
sys.exit(bool(bad))
