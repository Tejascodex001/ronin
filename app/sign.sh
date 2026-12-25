#!/bin/zsh
# Signs an app with Ronin's own permanent key, so macOS keeps its permissions after an update.
# The key's keychain is on the search list only while signing.
set -e; K=~/Library/Keychains/ronin-signing.keychain-db; H=8B7F61896B2BC5E1EBA1F39BACAFA453D024870A
# Somebody else's Mac: signed without a name. It works, but macOS asks for Ronin's permissions again after every new build.
if [ ! -f "$K" ]; then
  codesign --force --timestamp=none --options runtime --sign - "$1"/Contents/Frameworks/*.dylib "$1"/Contents/Helpers/*.dylib(N)
  [ -f "$1/Contents/Helpers/llama-server" ] && codesign --force --timestamp=none --options runtime --entitlements "${0:A:h}/helper.entitlements" --sign - "$1/Contents/Helpers/llama-server"
  codesign --force --timestamp=none --options runtime --entitlements "${0:A:h}/ronin.entitlements" --sign - "$1"; echo "signed for this Mac only, without a key of your own"; exit 0
fi
old=("${(@f)$(security list-keychains -d user | sed -E 's/^ *"(.*)"$/\1/')}"); [ ${#old} -ge 1 ] && [ -f "$old[1]" ]
[[ " $old " == *"$K"* ]] && old=("${(@)old:#$K}")
trap 'security list-keychains -d user -s "${old[@]}"' EXIT INT TERM
# The password goes in by a pipe: on a command line, other programs could see it.
print -r -- "unlock-keychain -p \"$(/bin/cat ${K:r}.pass)\" \"$K\"" | security -i >/dev/null
security list-keychains -d user -s "${old[@]}" $K
# Hardened: no other program can load code into Ronin or read his memory. The libraries are signed first, without extra rights.
codesign --force --timestamp=none --options runtime --sign $H "$1"/Contents/Frameworks/*.dylib "$1"/Contents/Helpers/*.dylib(N)
[ -f "$1/Contents/Helpers/llama-server" ] && codesign --force --timestamp=none --options runtime --entitlements "${0:A:h}/helper.entitlements" --sign $H "$1/Contents/Helpers/llama-server"
codesign --force --timestamp=none --options runtime --entitlements "${0:A:h}/ronin.entitlements" --sign $H "$1"
