#!/bin/zsh
# Builds Ronin.app next to this script.
set -e; OUT=${1:-build}
cd "${0:A:h}"; A=$OUT/Ronin.app/Contents
mkdir -p $A/MacOS $A/Frameworks $A/Resources/voice
# FAST=1 gives a quick build for testing.
# TEST=1 also puts the test modes in (--ask, --tool, --yes and so on). FAST has them too. The app you use must not have them.
[ -n "$FAST" ] && O=(-Onone) || O=(-O); [ -n "$FAST$TEST" ] && O+=(-D RONIN_TEST)
swiftc $O -swift-version 5 -parse-as-library -target arm64-apple-macosx26.0 -I vendor/include -L vendor/lib -lsherpa-onnx-c-api -Xlinker -rpath -Xlinker @executable_path/../Frameworks -F/System/Library/PrivateFrameworks -framework SkyLight Sources/*.swift -o $A/MacOS/Ronin
cp vendor/lib/*.dylib $A/Frameworks/; cp vendor/voice/* $A/Resources/voice/; mkdir -p $A/Helpers; [ -f vendor/understand/llama-server ] && cp vendor/understand/* $A/Helpers/; [ -f Ronin.icns ] && cp Ronin.icns $A/Resources/
cat > $A/Info.plist <<'P'
<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>local.ronin.assistant</string><key>CFBundleName</key><string>Ronin</string><key>CFBundleExecutable</key><string>Ronin</string>
<key>CFBundlePackageType</key><string>APPL</string><key>CFBundleShortVersionString</key><string>0.3</string><key>CFBundleVersion</key><string>3</string><key>CFBundleIconFile</key><string>Ronin</string><key>RoninBrain</key><string>BRAIN</string><key>LSMinimumSystemVersion</key><string>26.0</string><key>LSUIElement</key><true/>
<key>NSMicrophoneUsageDescription</key><string>Ronin listens while he is open, or while you hold Control+Option+Space. Speech is turned into text on this Mac.</string>
<key>NSSpeechRecognitionUsageDescription</key><string>Ronin turns your speech into text on this Mac.</string>
<key>NSAppleEventsUsageDescription</key><string>Ronin controls the apps you ask him to use, and reads the page open in your browser when you ask about it.</string>
<key>NSCalendarsFullAccessUsageDescription</key><string>Ronin tells you what is on your calendar, and adds or moves events when you ask.</string>
<key>NSRemindersFullAccessUsageDescription</key><string>Ronin reads your reminders, adds new ones and ticks them off when you ask.</string>
<key>NSContactsUsageDescription</key><string>Ronin looks up the address of a person you want to write to.</string>
<key>NSAppTransportSecurity</key><dict><key>NSAllowsArbitraryLoads</key><true/></dict>
</dict></plist>
P
# The address of your own server is kept out of the code: put it in brain.local, and the name of its model on a second line. Without it, Ronin starts with no brain and helps to pick one.
M=""; [ -n "$NOBRAIN" ] && B="" || { B=$(sed -n 1p brain.local 2>/dev/null || true); M=$(sed -n 2p brain.local 2>/dev/null || true); }
plutil -replace RoninBrain -string "$B" $A/Info.plist; plutil -replace RoninModel -string "$M" $A/Info.plist
cp blender/bridge.py $A/Resources/blender.py; cp remote/phone.html $A/Resources/; sips -s format png -z 512 512 Ronin.icns --out $A/Resources/phone.png >/dev/null; [ -f ../android/ronin.apk ] && cp ../android/ronin.apk $A/Resources/ || rm -f $A/Resources/ronin.apk
mkdir -p $A/Resources/packs; cp packs/* $A/Resources/packs/; mkdir -p $A/Resources/licences; cp ../NOTICES.md licences/* $A/Resources/licences/
./sign.sh $OUT/Ronin.app
echo "built $(du -sh $OUT/Ronin.app | cut -f1)"
