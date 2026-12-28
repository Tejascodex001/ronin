# Building Ronin, and finding your way in the code

[← Back to the README](../README.md)

## More about building

- `FAST=1 app/build.sh build-01` is quicker, for testing.
- Build him on the device you use him on. A copy sent from another device is stopped by macOS until you allow it in System Settings, Privacy & Security.
- Without a signing key of your own, macOS asks for Ronin's permissions (Accessibility, Microphone and so on) again after every new build. `app/sign.sh` uses a key if you have one; put your own in there.
- If you run your own model server, you can build its address in: put it in `app/brain.local`, such as `http://my-server:8888/v1`, and the name of its model on a second line. Git never takes this file.
- `app/share.sh` makes a copy for other people, without your server's address or the test modes, and stops if it finds either. It only makes the file; it sends nothing.
- `NOTICES.md` lists the parts made by others and their licences.

## What is where

The Swift files are in `app/Sources`.

| File | What it does |
| --- | --- |
| `Ronin.swift` | The panel's logic, instant commands, questions to you |
| `Brain.swift` | A job from question to answer, and who takes over |
| `Providers.swift`, `BrainPage.swift` | The list of brains, and its page in Settings |
| `Switch.swift` | Which brain does what, and "switch to…" |
| `Logins.swift` | Several accounts with the same company: adding, signing in, removing. Tests, with pretend programs: `app/bench/providers/logins.py app/build-01` |
| `Sense.swift`, `SmallModelView.swift` | The quick model for everyday words, trying one of your own, and choosing it in Settings and on the "Set up" page. Tests: `app/bench/providers/small.py app/build-01/Ronin.app`, `app/bench/decide/sense.py app/build-01/Ronin.app`, and `names.py` there for the names of apps |
| `Wire.swift`, `Claude.swift`, `Codex.swift` | Talking to servers, Claude Code and Codex |
| `Repair.swift`, `Keychain.swift` | Mending tool calls, keeping keys |
| `Tools.swift` | Everything he can do |
| `Screen.swift`, `Windows.swift` | Seeing and using apps, also in the background |
| `Guard.swift` | What commands may do |
| `Lend.swift` | Lending his eyes and hands to other agents over MCP. Tests: `app/bench/lend/run.py app/build-01`, and `real.py` with a real Claude Code or Codex |
| `Owner.swift` | Telling your voice from others. Tests: `app/bench/voice/run.py app/build-01 <recordings>` |
| `Blender.swift`, `app/blender/bridge.py` | Working in Blender: the tool, and the part that runs inside Blender. Tests, which ask Blender and not Ronin: `app/bench/blender/run.py app/build-01 <folder>`, and `bridge.py` for what the steps may not do |
| `Slides.swift` | Presentations. Tests: `app/bench/slides/run.py app/build-01 <folder>` |
| `Paper.swift` | Letters, invoices and PDFs. Tests: `app/bench/paper/run.py app/build-01` |
| `Day.swift` | Calendar, reminders, contacts. `--day-test` tries it in a calendar of its own |
| `Film.swift` | Looking into videos and editing them. Tests, checked with ffmpeg: `app/bench/film/run.py app/build-01 <folder> <recordings>` |
| `Overdrive.swift` | What stays blocked when all questions are off |
| `Outside.swift` | Text from files and pages: marks it, and asks before an act that came from it |
| `Ear.swift`, `Voice.swift` | Hearing and speaking |
| `Web.swift`, `Research.swift`, `Report.swift` | Search, reading pages, research reports |
| `T3.swift` | Handing coding jobs to T3 Code |
| `Agents.swift` | What all your agents and terminals are doing, what went wrong in one, answering one. Tests: `app/bench/agents/run.py app/build-01` |
| `Phone.swift` | Trying out phone apps on an Android emulator or the iPhone simulator, without a window. Tests: `app/bench/phone/run.py app/build-01` |
| `Remote.swift`, `RemotePage.swift`, `app/remote/phone.html`, `android/` | Your phone as a remote control: the small server inside Ronin, its page in Settings, the page the phone shows, and the Android app around it. Tests: `app/bench/remote/run.py app/build-01` |
| `Tabs.swift` | Opening, finding and closing tabs of your own browser |
| `Recorder.swift` | Recording the screen by a sentence. Tests for this and other things that went wrong in real talks: `app/bench/decide/evening.py app/build-01` |
| `Knowhow.swift` | What worked in earlier jobs, and how-tos you teach him |
| `Connect.swift`, `ConnectWire.swift`, `ConnectSign.swift`, `ConnectView.swift` | Services you connect, such as Notion or Gmail (MCP): the two tools for the brain, the talk with a service, signing in, the page in Settings. Tests: `app/bench/connect/run.py app/build-01` |

## Tests

`app/bench/providers/run.py app/build-01` tests the brains against a pretend server. It needs no key or login.

`app/bench/tricks/` tests whether planted text can mislead him: `rules.py build-01/Ronin.app` checks the app's own rules in seconds, `run.py build-01/Ronin.app` does 30 real jobs with DeepSeek, one at a time.

`web/` and the `.mjs` files are early tries at a 3D face, no longer used.
