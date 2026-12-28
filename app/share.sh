#!/bin/zsh
# Makes a copy of Ronin for other people: shared/Ronin.dmg. It sends nothing. Never pass on your own build: the address of your server is inside it.
set -e; cd "${0:A:h}"; O=shared; rm -rf $O; mkdir -p $O/Ronin
NOBRAIN=1 ./build.sh $O/work
A=$O/work/Ronin.app
# Looked at once more before it leaves: no server address, no test modes, no name or folder of yours.
if [ -s brain.local ]; then H=$(sed -n 1p brain.local | sed -E 's#^[a-z]+://##; s#[:/].*##' | tr -d ' \n'); grep -rqF -- "$H" $A && { print -u2 "Your server's address is still in it. Stopped."; exit 1; }; fi
[ -z "$(plutil -extract RoninBrain raw $A/Contents/Info.plist)" ] || { print -u2 "There is an address in Info.plist. Stopped."; exit 1; }
strings -a $A/Contents/MacOS/Ronin | grep -qE "^--(yes|tool|ask)$|/Users/$USER" && { print -u2 "Test modes or your folder are still in it. Stopped."; exit 1; }
codesign --verify --deep --strict $A
mv $A $O/Ronin/; cp for-friends.txt "$O/Ronin/Start here.txt"; rm -rf $O/work
# The usual Mac window: drag Ronin onto Applications.
ln -s /Applications $O/Ronin/Applications
hdiutil create -quiet -volname Ronin -srcfolder $O/Ronin -format ULFO -ov $O/Ronin.dmg; rm $O/Ronin/Applications
echo "ready: $PWD/$O/Ronin.dmg, $(du -h $O/Ronin.dmg | cut -f1)"
