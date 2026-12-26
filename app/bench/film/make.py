"""Films to test with, where the right answer is known: every scene has its own colour, the speech is by real people reading. python3 make.py <folder> <LibriSpeech dev-clean-2>"""
import glob, os, subprocess, sys
O, R = sys.argv[1:3]; os.makedirs(O, exist_ok=True)
def ff(*a): subprocess.run(["ffmpeg", "-v", "error", "-y", *a], check=True)
f = sorted(glob.glob(R + "/1272/*/*.flac"))[:40]; pick = [x for x in f if 3 < float(subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", x], capture_output=True, text=True).stdout) < 6][:3]
# A talk: three sentences, long pauses, quiet, over a moving picture.
ff(*sum((["-i", x] for x in pick), []), "-filter_complex", "[0]aresample=48000,apad=pad_dur=2.5[a];[1]aresample=48000,apad=pad_dur=3[b];[2]aresample=48000,apad=pad_dur=2[c];[a][b][c]concat=n=3:v=0:a=1,volume=-14dB[o]", "-map", "[o]", O + "/talk.wav")
d = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", O + "/talk.wav"], capture_output=True, text=True).stdout.strip()
ff("-f", "lavfi", "-i", f"testsrc2=s=1280x720:r=30:d={d}", "-i", O + "/talk.wav", "-c:v", "h264_videotoolbox", "-b:v", "4M", "-c:a", "aac", "-shortest", O + "/talk.mp4"); os.remove(O + "/talk.wav")
# Four scenes of 3 seconds: red, green, blue, yellow, with a tone each.
c = ["red", "green", "blue", "yellow"]; ff(*sum((["-f", "lavfi", "-i", f"color={x}:s=1280x720:r=30:d=3"] for x in c), []), "-f", "lavfi", "-i", "sine=440:d=12", "-filter_complex", "[0][1][2][3]concat=n=4[v]", "-map", "[v]", "-map", "4", "-c:v", "h264_videotoolbox", "-b:v", "2M", "-c:a", "aac", O + "/scenes.mp4")
# Filmed upright on a phone: the picture lies on its side and says so. The top is white.
ff("-f", "lavfi", "-i", "color=gray:s=1280x720:r=30:d=4", "-vf", "drawbox=x=0:y=0:w=200:h=720:color=white:t=fill", "-c:v", "h264_videotoolbox", "-b:v", "2M", O + "/p.mp4"); ff("-display_rotation", "-90", "-i", O + "/p.mp4", "-c", "copy", O + "/phone.mp4"); os.remove(O + "/p.mp4")
ff("-f", "lavfi", "-i", "sine=220:d=8", "-f", "lavfi", "-i", "sine=330:d=8", "-filter_complex", "amix=2", "-c:a", "aac", O + "/song.m4a"); ff("-f", "lavfi", "-i", "color=purple:s=800x600:d=1", "-frames:v", "1", O + "/photo.png")
# Four photos of a trip, each of its own colour with a white square in the middle, two of them upright.
os.makedirs(O + "/trip", exist_ok=True)
for i, (x, z) in enumerate(zip(c, ("1600x1200", "1200x1600", "1600x1200", "1200x1600"))): ff("-f", "lavfi", "-i", f"color={x}:s={z}:d=1", "-vf", "drawbox=x=iw/2-450:y=ih/2-60:w=120:h=120:color=white:t=fill", "-frames:v", "1", f"{O}/trip/{i + 1}.png")
# Somebody who says um a lot.
subprocess.run(["say", "-v", "Samantha", "-o", O + "/um.aiff", "So, um, I think we should, uh, start the project on Monday. Um, and then, uh, we can show it to the team on Friday."], check=True)
ff("-i", O + "/um.aiff", "-f", "lavfi", "-i", "testsrc2=s=1280x720:r=30", "-shortest", "-map", "1:v", "-map", "0:a", "-c:v", "h264_videotoolbox", "-b:v", "4M", "-c:a", "aac", O + "/um.mp4"); os.remove(O + "/um.aiff"); print(pick, d)
