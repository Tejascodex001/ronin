#!/bin/zsh
# Signs an app with Ronin's own permanent key, so macOS keeps its permissions after an update.
# The key's keychain is on the search list only while signing.
set -e; K=~/Library/Keychains/ronin-signing.keychain-db; H=8B7F61896B2BC5E1EBA1F39BACAFA453D024870A
old=("${(@f)$(security list-keychains -d user | sed -E 's/^ *"(.*)"$/\1/')}"); [ ${#old} -ge 1 ] && [ -f "$old[1]" ]
[[ " $old " == *"$K"* ]] && old=("${(@)old:#$K}")
trap 'security list-keychains -d user -s "${old[@]}"' EXIT INT TERM
security unlock-keychain -p "$(/bin/cat ${K:r}.pass)" $K
security list-keychains -d user -s "${old[@]}" $K
codesign --force --deep --timestamp=none --sign $H "$1"
