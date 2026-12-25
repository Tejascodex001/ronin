#!/bin/bash
# Make a throwaway certificate and token, then start both controllers.
set -eu
umask 077
openssl req -x509 -newkey rsa:3072 -noenc -sha256 -days 30 -subj /CN=target \
  -keyout /creds/key.pem -out /creds/cert.pem \
  -addext 'subjectAltName=DNS:target,DNS:localhost' \
  -addext 'basicConstraints=critical,CA:FALSE' -addext 'extendedKeyUsage=serverAuth' 2>/dev/null
openssl rand -hex 32 | tr -d '\n' > /creds/token
export NOCA_SERVICE_TLS_CERT_FILE=/creds/cert.pem NOCA_SERVICE_TLS_KEY_FILE=/creds/key.pem
export NOCA_SERVICE_AUTH_TOKEN_FILE=/creds/token NOCA_SERVICE_AUTH_PUBLIC_DOCS=false
export BROWSER_HEADLESS=true BROWSER_EXECUTABLE_PATH=/usr/bin/chromium
umask 022
C=/opt/noca/controllers; P=/opt/noca/venv/bin/python
mkdir -p ~/.noca-terminal ~/.noca-browser
(cd ~/.noca-browser && PYTHONPATH=$C exec $P $C/browser_controller/launcher.py) > ~/.noca-browser/out.log 2>&1 &
# The shell NOCA drives starts in the job folder when there is one.
cd ~/.noca-terminal
PYTHONPATH=$C TERMINAL_USE_RELOAD=false $P $C/terminal_controller/run_server.py > out.log 2>&1 &
wait -n
