# Ronin

A small helper for the Mac. Press **Control+Option+Space**, say or type what you want, and he does it: opens apps and pages, searches and reads the web, sorts files, fills in forms, changes settings, and clicks and types in any open app while you keep working in yours.

- **Brain:** DeepSeek on your own server first, Claude as the backup. Pick which one in Settings.
- **Coding jobs** go to T3 Code. He asks which project, and whether to use an old thread or a new one.
- **Stop him:** Esc twice from any app, or say "stop".
- **Safety:** passwords, terminals and privacy settings are off limits or always ask first. Commands run inside a macOS sandbox, and deleting means moving to the Trash.

## Know-how

When a job needed a few tries, Ronin notes the way that worked and starts with it next time. The notes are short text files in `~/Library/Application Support/Ronin/knowhow`: one per app or kind of job. Read them, or delete one to make him forget it. He builds them only from fixed words (programs, options, kinds of files, keys, an app's own button names), never from what a page or file says, and never with your file names or typed text.

You can also teach him: "remember how to do the weekly report: open the sales sheet, then…", or explain something and then say "learn this".

## Build

Needs macOS 26 on Apple silicon and Xcode's command line tools.

1. Put the big files, which are not in this repo, into `app/vendor`:
   - `lib/`: `libsherpa-onnx-c-api.dylib` and `libonnxruntime.1.dylib` from [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx)
   - `voice/`: the Supertonic 3 voice files for sherpa-onnx (from its `tts-models` releases)
2. Put the address of the DeepSeek server in `app/brain.local`, one line, such as `http://my-server:8888/v1`.
3. Run `app/build.sh build-01`. `FAST=1 app/build.sh build-01` is quicker, for testing.

`app/sign.sh` signs with a key that lives only in the keychain of the Mac it was made on. It keeps the app's permissions after an update. On another Mac, replace it with your own signing.

## What is where

| File | What it does |
| --- | --- |
| `Ronin.swift` | The panel's logic, instant commands, questions to you |
| `Brain.swift`, `Claude.swift` | Talking to DeepSeek and Claude |
| `Tools.swift` | Everything he can do |
| `Screen.swift`, `Windows.swift` | Seeing and using apps, also in the background |
| `Guard.swift` | What commands may do |
| `Ear.swift`, `Voice.swift` | Hearing and speaking |
| `Web.swift`, `Research.swift`, `Report.swift` | Search, reading pages, research reports |
| `T3.swift` | Handing coding jobs to T3 Code |
| `Knowhow.swift` | What worked in earlier jobs, and how-tos you teach him |

`web/` and the `.mjs` files are early tries at a 3D face, no longer used.
