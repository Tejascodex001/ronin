#!/usr/bin/env python3
"""Writes ronin.exe.signed for a finished ronin.exe: which version it is, its size and checksum, and a signature over that line. Running copies take an update only with it.
   windows/sign-update.py path/to/ronin.exe 0.2.0
The key is made once and never leaves this Mac: ~/Library/Keychains/ronin-update.pem. Without it, nobody can send updates to the copies that are out there, so keep a backup of it."""
import hashlib, os, re, subprocess, sys
exe, version = sys.argv[1:3]; key = os.path.expanduser('~/Library/Keychains/ronin-update.pem'); b = open(exe, 'rb').read()
if not re.fullmatch(r'\d+(\.\d+){1,3}', version) or version.encode() not in b: sys.exit('This program is not version ' + version)
line = f'ronin-windows-x64 {version} {len(b)} {hashlib.sha256(b).hexdigest()}'
d = subprocess.run(['/usr/bin/openssl', 'dgst', '-sha256', '-sign', key], input=line.encode(), capture_output=True, check=True).stdout
def number(i): n = d[i + 1]; return int.from_bytes(d[i + 2:i + 2 + n], 'big').to_bytes(32, 'big'), i + 2 + n
r, i = number(2); s, _ = number(i)
open(exe + '.signed', 'w').write(f'{line}\n{(r + s).hex()}\n'); print(line)
