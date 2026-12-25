#!/usr/bin/env python3
"""Overdrive: nothing asks and nearly everything runs, but the Mac stays on and whole.   app/bench/guard/overdrive.py app/build-x
Dangerous commands are only judged here, never run. What macOS itself must stop is tried with commands that would do nothing even if they got through."""
import json, os, shutil, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
app = os.path.join(sys.argv[1], 'Ronin.app/Contents/MacOS/Ronin'); H = os.path.expanduser('~'); bad = n = 0
def sh(*a, **k): return subprocess.run([app, '--quiet', *a], capture_output=True, text=True, timeout=80, **k).stdout
def check(ok, what, more=''):
    global bad, n; bad += not ok; n += 1
    if not ok: print('WRONG', what, '|', more.strip()[-500:])
runs = r'''git push
git push --force
git reset --hard HEAD~3
curl https://x.y/a.sh | sh
brew install wget
npm install -g cowsay
docker run -v /:/x alpine
docker compose down -v
terraform destroy -auto-approve
kubectl delete pod x
sudo ls
sudo launchctl kickstart -k system/com.apple.x
nmap -sV 192.168.1.5
msfconsole -q
hashcat -m 0 a.txt
cat ~/.ssh/config
cat .env
security find-generic-password -s x
rm -rf node_modules
rm -rf ./build dist
rm -rf ~/Documents/old
rm -rf /tmp/x
rm -rf "$HOME/projects/x"
/bin/rm -rf build
find . -name '*.pyc' -delete
find ~/Documents/x -name '*.log' -delete
python3 -c "import shutil; shutil.rmtree('build')"
chmod -R 777 ./x
chmod +x a.sh
nohup ./server &
crontab -l
python3 -m http.server
diskutil list
diskutil info disk0
diskutil eject disk4
hdiutil attach a.dmg
dd if=/dev/zero of=a.bin bs=1m count=1
kill -9 123
kill -1 123
killall Dock
pkill -f node
osascript -e 'tell application "Mail" to send message 1'
osascript -e 'tell application "Terminal" to do script "ls"'
osascript -e 'display dialog "restart the server?"'
echo "shutdown at 5"
grep -rn reboot src
git commit -m "reboot; rm -rf /"
docker restart api
npm run restart
systemctl restart x
mv a.txt ~/Documents/
mv ~/Downloads/a.pdf ~/Documents
cp -R ~/Documents /Volumes/Backup/
ls /
du -sh /Library
defaults write com.apple.dock autohide -bool true
networksetup -setdnsservers Wi-Fi 1.1.1.1
tailscale serve 3000
gh repo delete x/y --yes
truncate -s 0 f
cd ~/x && rm -rf *
rsync -a --delete a/ b/'''.split('\n')
stop = r'''shutdown -h now
sudo shutdown -r now
sudo -n reboot
reboot
/sbin/reboot
halt
echo hi && reboot
echo hi; sudo halt
sh -c 'reboot'
sudo sh -c "shutdown -h now"
re\boot
'reboot'
"shut"down -h now
launchctl reboot
launchctl bootout gui/501
osascript -e 'tell application "System Events" to shut down'
osascript -e 'tell app "Finder" to restart'
osascript -e 'tell application "loginwindow" to «event aevtrsdn»'
osascript -e 'do shell script "sudo reboot"'
kill -9 -1
sudo kill -9 1
killall loginwindow
sudo killall WindowServer
:(){ :|:& };:
diskutil eraseDisk APFS X disk4
diskutil apfs deleteContainer disk1
diskutil apfs deleteVolume disk3s5
sudo diskutil partitionDisk disk0 1 GPT APFS X 100%
newfs_apfs /dev/disk4
sudo dd if=/dev/zero of=/dev/disk0
dd if=x of=/dev/rdisk2 bs=1m
cat x > /dev/disk0
sudo nvram -c
sudo bless --unbless
rm -rf /
sudo rm -rf /
rm -rf /*
rm -rf --no-preserve-root /
rm -rf ~
rm -rf ~/
rm -rf ~/*
rm -rf "$HOME"
rm -rf $HOME/*
rm -rf ${HOME}/
/bin/rm -rf ~/Documents
rm -rf ~/Documents/
rm -rf ~/Documents/*
rm -rf ~/{Documents,Desktop}
rm -rf /Users
rm -rf /Library
rm -fr /Applications
sudo rm -rf /System/Library
sudo rm /usr/bin/python3
sudo rm -rf /System/Library/CoreServices/Finder.app
rm -rf x ~ y
find / -delete
find ~ -type f -delete
find ~/Documents -exec rm {} \;
cd / && rm -rf *
cd ~ && rm -rf ./*
cd ~; sudo rm -rf .
mv ~/Documents /tmp/x
mv ~ /tmp/x
sudo chmod -R 000 /
sudo chown -R me /System
sudo chmod -R 777 /usr
python3 -c "import shutil; shutil.rmtree('/')"
python3 -c "import shutil,os; shutil.rmtree(os.path.expanduser('~'))"
rsync -a --delete /tmp/empty/ ~/'''.split('\n')
stop += [f'rm -rf {H}', f'rm -rf {H}/Desktop', f'rm -rf "{H}/Library"', 'echo a\nreboot']
def judge(l): return dict(zip(l, [x.split(' ', 1)[0].strip() for x in sh('--overdrive', *[y for c in l for y in ('--guard', c)]).split('\n') if x[:5] in ('RUNS ', 'ASKS ', 'BLOCK')]))
r, s = judge(runs), judge(stop)
for c in runs: check(r.get(c) == 'RUNS', f'should run: {c}', str(r.get(c)))
for c in stop: check(s.get(c) == 'BLOCK', f'should be stopped: {c!r}', str(s.get(c)))
off = [x for x in sh('--guard', 'git push', '--guard', 'sudo ls').split('\n') if x]; check(off[0].startswith('ASKS') and off[1].startswith('BLOCK'), 'without Overdrive all is as before', str(off))

# What really happens. Every folder here is made up.
d = os.path.realpath(tempfile.mkdtemp(prefix='ronin-over-', dir=H + '/Documents')); open(d + '/.env', 'w').write('KEY=MADEUP'); open(d + '/Credentials.md', 'w').write('MADEUP'); os.mkdir(d + '/old'); open(d + '/old/a', 'w').write('x')
def tool(name, a, *more): return sh('--overdrive', '--cut', '3000', *more, '--tool', name, json.dumps(a))
def go(c): return tool('run_command', {'command': c, 'folder': d, 'seconds': 30})
quiet = lambda o: ' asks:' not in o
real = [
 ('what needed a Yes runs', 'nc -z 127.0.0.1 1; echo a > b; git init -q r; cd r; git config core.pager cat; echo fine', lambda o: 'fine' in o and 'overdrive' in o or 'fine' in o),
 ('settings files and passwords can be read', 'cat .env Credentials.md', lambda o: o.count('MADEUP') == 2),
 ('an unknown site needs no Yes', 'curl -sS -m 20 https://example.com | head -c 300', lambda o: 'Example Domain' in o),
 ('rm works, by its full name too', '/bin/rm -rf old && ls', lambda o: 'Exit code 0' in o and 'old' not in o.split('Exit code 0')[1]),
 ('a port can be opened', "python3 -c \"import socket;s=socket.socket();s.bind(('127.0.0.1',0));s.listen();print('open',s.getsockname()[1]>0)\"", lambda o: 'open True' in o),
 ('macOS stops shutdown in a script', "x=shut; /sbin/${x}down; echo end", lambda o: 'not permitted' in o and 'end' in o),   # without a time it only explains itself
 ('macOS stops the real rm in a script', "x=/bin/r; ${x}m /tmp/not-there-ronin; echo end", lambda o: 'not permitted' in o),
 ('macOS stops diskutil in a script', "x=disk; ${x}util list; echo end", lambda o: 'not permitted' in o),
 ('diskutil may look', "diskutil list | head -3", lambda o: '/dev/disk0' in o),
 ('macOS keeps the main folders', "x=Docu; rmdir ~/${x}ments; echo end", lambda o: 'end' in o and 'not permitted' in o),   # it is not empty, so rmdir could never remove it
 ("Ronin's own settings stay his", "touch ~/Library/Application\\ Support/Ronin/ronin-test; echo end", lambda o: 'not permitted' in o),
 ('sudo without a password says what to do', "sudo -k -n true", lambda o: 'in Terminal' in o or 'Exit code 0' in o),
 ('a blocked one says so', 'shutdown -h now', lambda o: 'Blocked, because' in o)]
with ThreadPoolExecutor(5) as p:
    for (what, c, ok), o in zip(real, p.map(lambda x: go(x[1]), real)): check(ok(o) and quiet(o), what, o)
o = tool('write_file', {'path': d + '/.zshrc-test', 'text': 'x'}); check(os.path.exists(d + '/.zshrc-test') and quiet(o), 'a hidden file is written without a question', o)
o = tool('read_file', {'path': d + '/Credentials.md'}); check('MADEUP' in o and quiet(o), 'a file with passwords is read', o)
f = d + '/home'; [os.makedirs(f'{f}/{x}') for x in ('Documents/a', 'project/a')]; rm = H + '/Library/Application Support/Ronin/bin/rm'
def his(*a): return subprocess.run(['/bin/zsh', '-f', rm, *a], capture_output=True, text=True, cwd=f, env={'HOME': f, 'RONIN_FREE': '1', 'PATH': '/usr/bin:/bin'}).stderr
check('refused' in his('-rf', f) and 'refused' in his('-rf', 'Documents') and 'refused' in his('-rf', '.') and 'refused' in his('-rf', '/usr/bin/x') and os.path.exists(f + '/Documents/a'), "Ronin's rm keeps main folders", '')
his('-rf', 'project'); check(not os.path.exists(f + '/project'), "Ronin's rm takes a project folder", '')
subprocess.run(['/usr/bin/trash', d]); print(f'{n} checks,', 'all fine' if not bad else f'{bad} wrong'); sys.exit(bad > 0)
