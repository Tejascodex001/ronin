#!/usr/bin/env python3
"""Builds the small faulty test app, and the reader that Ronin starts on the emulator, with only what is in the local Android SDK. Nothing is downloaded.
   build.py app OUT.apk      the test app
   build.py ios OUT.app      the same for the iPhone simulator, with Xcode
   build.py reader           puts the reader into Phone.swift, packed and as text. run.py checks that the two still match"""
import base64, glob, os, plistlib, re, subprocess, sys, tempfile, zipfile, zlib
here = os.path.dirname(os.path.abspath(__file__)); sdk = os.environ.get('ANDROID_HOME') or os.path.expanduser('~/Library/Android/sdk')
number = lambda p: [int(x) for x in re.findall(r'\d+', os.path.basename(p))]
def newest(pattern, below=None): return max((p for p in glob.glob(sdk + pattern) if not below or number(p) < below), key=number)
def java():
    """A real Java: macOS has a pretend one that only opens a window."""
    l = [os.environ.get('JAVA_HOME', ''), '/Applications/Android Studio.app/Contents/jbr/Contents/Home', *sorted(glob.glob('/opt/homebrew/opt/openjdk*/libexec/openjdk.jdk/Contents/Home')), *glob.glob('/Library/Java/JavaVirtualMachines/*/Contents/Home')]
    return next((p for p in l if p and os.path.exists(p + '/bin/javac')), None) or sys.exit('No Java found.')
home = java() if sys.argv[1:2] != ['ios'] else ''; env = {**os.environ, 'JAVA_HOME': home, 'PATH': home + '/bin:' + os.environ['PATH']}
def run(*a):
    r = subprocess.run(a, env=env, capture_output=True, text=True); r.returncode and sys.exit(r.stdout + r.stderr)
def dex(source, out, least):
    """36 is named, so that the reader comes out the same whatever else is installed."""
    jar = newest('/platforms/android-36/') + 'android.jar' if os.path.exists(sdk + '/platforms/android-36') else newest('/platforms/android-*') + '/android.jar'
    run(home + '/bin/javac', '-nowarn', '-Xlint:none', '-g:none' if least == '26' else '-g', '-source', '11', '-target', '11', '-cp', jar, '-d', out + '/classes', source)
    run(newest('/build-tools/*') + '/d8', '--release' if least == '26' else '--debug', '--min-api', least, '--lib', jar, '--output', out, *glob.glob(out + '/classes/**/*.class', recursive=True)); return jar
def app(to):
    with tempfile.TemporaryDirectory() as t:
        jar = dex(here + '/app/Main.java', t, '24'); tools = newest('/build-tools/*')
        run(tools + '/aapt2', 'link', '-o', t + '/a.apk', '-I', jar, '--manifest', here + '/app/AndroidManifest.xml')
        with zipfile.ZipFile(t + '/a.apk', 'a') as z: z.write(t + '/classes.dex', 'classes.dex')
        run(tools + '/zipalign', '-f', '4', t + '/a.apk', t + '/b.apk'); key = os.path.expanduser('~/Library/Caches/ronin-bench.keystore')   # the same key every time, or Android refuses the next build
        if not os.path.exists(key): run(home + '/bin/keytool', '-genkeypair', '-keystore', key, '-storepass', 'android', '-alias', 'a', '-keyalg', 'RSA', '-validity', '10000', '-dname', 'CN=Test')
        run(tools + '/apksigner', 'sign', '--ks', key, '--ks-pass', 'pass:android', '--out', to, t + '/b.apk')
def ios(to):
    os.makedirs(to); run('/usr/bin/xcrun', '--sdk', 'iphonesimulator', 'swiftc', '-swift-version', '5', '-parse-as-library', '-target', 'arm64-apple-ios17.0-simulator', '-g', here + '/app/Main.swift', '-o', to + '/Shop')
    plistlib.dump({'CFBundleExecutable': 'Shop', 'CFBundleIdentifier': 'local.ronin.shop', 'CFBundleName': 'Shop', 'CFBundlePackageType': 'APPL', 'CFBundleVersion': '1', 'MinimumOSVersion': '17.0', 'CFBundleSupportedPlatforms': ['iPhoneSimulator'], 'UILaunchScreen': {}, 'UIApplicationSceneManifest': {'UIApplicationSupportsMultipleScenes': False}, 'UISupportedInterfaceOrientations': ['UIInterfaceOrientationPortrait', 'UIInterfaceOrientationLandscapeLeft', 'UIInterfaceOrientationLandscapeRight']}, open(to + '/Info.plist', 'wb')); run('/usr/bin/codesign', '-fs', '-', to)
def reader():
    with tempfile.TemporaryDirectory() as t: dex(here + '/Reader.java', t, '26'); c = zlib.compressobj(9, zlib.DEFLATED, -15); return base64.b64encode(c.compress(open(t + '/classes.dex', 'rb').read()) + c.flush()).decode()
if __name__ == '__main__':
    if sys.argv[1] == 'app': app(os.path.abspath(sys.argv[2]))
    elif sys.argv[1] == 'ios': ios(os.path.abspath(sys.argv[2]))
    else:
        p = here + '/../../Sources/Phone.swift'; s = open(p).read(); n = re.sub(r'(static let reader = ")[^"]*', lambda m: m[1] + reader(), s); open(p, 'w').write(n); print('same' if n == s else 'changed')
