# Ronin

A small helper for the Mac. Press **Control+Option+Space**, say or type what you want, and he does it: opens apps and pages, searches and reads the web, sorts files, fills in forms, changes settings, and clicks and types in any open app while you keep working in yours.

- **Brain:** the AI you pick: a login you already have, a key from an AI company, or a model on your own computer. Add more as backups.
- **Coding jobs** go to T3 Code. He asks which project, and whether to use an old thread or a new one, and who does it: every Claude, ChatGPT, Antigravity, OpenCode or Grok that is signed in there. Or say it: "give this to Antigravity".
- **Many agents at once:** ask "what are all my agents doing?", "what went wrong in the second one?" or "tell that one to go on". He sees T3 Code, Claude Code, Codex, tmux and other work in terminals, and shows you the exact text before he sends anything.
- **Everyday words:** "I can barely hear it" or "let the second Claude answer" works at once, through a quick model. None comes with the app. In Settings, General you pick one: the recommended d3-lite (1.1 GB, runs on your Mac), a model file of your own, any server, or none. It may only change the sound, the music, the screen light and which brain answers. It acts only when it is at least 84% sure; everything else goes to the brain.
- **Apps by name:** "open my browser" is always the browser macOS opens links in. An app's name opens that app; when more than one fits, he asks which.
- **Stop him:** Esc twice from any app, or say "stop".
- **Safety:** passwords, terminals and privacy settings are off limits or always ask first. Commands run inside a macOS sandbox, and deleting means moving to the Trash. What files and pages say is never taken as your wish: when an act comes from a text he read and not from your words, he asks first.
- **Overdrive** (Settings, Safety; off unless you switch it on by hand): he asks nothing and runs every command, opens every file and app, and sends and buys without a question, at your own risk. Only shutting down, restarting and logging out, erasing disks, and deleting macOS or a whole main folder stay blocked. Those blocks catch the known ways, not every possible one. An orange label in the panel shows that it is on.

## Pick your brain

Open Settings, Brain, and click "Add a brain…". The first one in the list answers. If it can't be reached, the next one takes over, but only when nothing was done yet.

**More than one brain at a time.** The first one does your everyday jobs and hands real programming to Claude. With several Claude logins Ronin asks which one, once in each talk; Settings, Coding can fix it. You can also just say it:

- "switch to Claude 2", "switch model", "switch back": from now on, until this talk ends
- "use DeepSeek for this: …", "use Claude 3 to fix the tests": only this job
- "use Claude 2 for coding": always

When a login reaches its limit in the middle of a job, the next brain goes on from there.

| What you have | What to do |
| --- | --- |
| Claude login | Install [Claude Code](https://code.claude.com) and sign in there once. For your own use only: Anthropic [doesn't allow](https://code.claude.com/docs/en/legal-and-compliance) an app to pass a Claude login on to other people. |
| ChatGPT login | Install [Codex](https://developers.openai.com/codex) and sign in there once. It counts towards the limits of your plan. |
| Gemini | Get a key from [Google AI Studio](https://aistudio.google.com/apikey). It has a free level, where Google may use what you send. |
| A key from OpenAI, Anthropic, OpenRouter, DeepSeek, Mistral, xAI, Groq or Together | Choose the company and paste the key. |
| Ollama, LM Studio, llama.cpp, vLLM | Start it and click "Look for models near me". It looks on this Mac and on your own computers in Tailscale. |
| Any other server that speaks the OpenAI way | Type its address. |

- **The model must be able to use tools.** "Check" tries that out. Small local models often can't, or do it badly. In Ollama, set the context length to 32,000 or more.
- **Gemini and Antigravity logins can't be his brain.** Google's terms [don't allow](https://geminicli.com/docs/resources/tos-privacy) other apps to use the Gemini CLI login, and [Antigravity's terms](https://antigravity.google/terms) don't allow it as the engine of another app's agent. For coding jobs, Antigravity works as itself, inside T3 Code.
- **Only Ronin's own tools.** With a Claude or ChatGPT login the program's own tools for files and commands are off, so all of Ronin's safety rules stay the same. A Codex that is too old for that is refused.
- **Keys** are kept in the macOS Keychain, and only sent over https, or to your own Mac, home network or Tailscale. After an update of Ronin, macOS asks once for each key whether he may still use it. Click "Allow".
- **Ask me before he acts** can be set for each brain.

**Several accounts.** Settings, Brain, "Your accounts" shows the Claude and ChatGPT logins on this Mac, and adds more: click "Add Claude…" or "Add ChatGPT…" and sign in on the company's own page. Each account keeps its login in a folder of its own on your Mac. Nothing about accounts is in this repo.

## A quick model of your own

Settings, General, "Everyday words". Three ways:

- **Recommended:** d3-lite. One click fetches it, and Ronin checks that the file is the right one.
- **A model file:** any GGUF file that llama.cpp opens, a decision model or a small chat model. It runs shut off from the internet and from your files.
- **A server:** llama.cpp, Ollama, vLLM or anything else that answers `/v1/systemone`, or chat servers that say how sure they are (`logprobs`). A server you already have as a brain is one click.

Ronin first tries yours with 94 sentences he knows. One that is sure of wrong answers, slow, or understands too little is not used, and he says why. Of the ones we tried on 25 December, d3-lite understood 57 of 104 quick sentences with no mistake, in 0.1 s each. A big DeepSeek on a server of our own understood 97 with 3 small mistakes, in 0.4 s. Laya, Kev 0.8B and Qwen 2.5 1.5B were turned away.

## Sharp eyes

Many things on a screen have no name a program can read: the tools of a photo app, clips on a timeline, a spot in a drawing. In Settings, General, "Sharp eyes" gets a small model (Holo 3.1 4B by H Company, Apache-2.0, 3.4 GB) that finds them by their looks. Ronin's brain says "the brush tool in the bar on the left", the model says where that is, and he clicks, drags or circles it.

- It runs on your Mac only, shut off from the internet and your files. It says where, never whether: all rules about what may be clicked stay the same.
- It needs about 4 GB of memory while he uses it, gives it back after two quiet minutes, and stays off when the Mac is short of memory.
- Measured on 26 December on an M5 with 16 GB, with 30 small things in four drawn windows (`app/bench/eyes`): it hit 27, in 0.55 s each once it has read the picture (2.2 s, which happens while the brain thinks). NorthCUA-Nano 9B hit 21 in 1.05 s. A big DeepSeek that sees pictures hit 4 in 4.6 s.

## Know-how

When a job needed a few tries, Ronin notes the way that worked and starts with it next time. The notes are short text files in `~/Library/Application Support/Ronin/knowhow`: one per app or kind of job. Read them, or delete one to make him forget it. He builds them only from fixed words (programs, options, kinds of files, keys, an app's own button names), never from what a page or file says, and never with your file names or typed text.

You can also teach him: "remember how to do the weekly report: open the sales sheet, then…", or explain something and then say "learn this".

## Build

Needs macOS 26 on Apple silicon and Xcode's command line tools.

1. Run `app/get-parts.sh`. It fetches the speech library, the built-in voice and the program that runs the small model, 190 MB, and checks them.
2. If you have your own DeepSeek server, put its address in `app/brain.local`, such as `http://my-server:8888/v1`, and the name of its model on a second line. Git never takes this file. Without that file, Ronin starts with no brain and you pick one in Settings.
3. Run `app/build.sh build-01`. `FAST=1 app/build.sh build-01` is quicker, for testing.

Without a signing key of your own, macOS asks for Ronin's permissions (Accessibility, Microphone and so on) again after every new build. `app/sign.sh` uses a key if you have one; put your own in there.

`NOTICES.md` lists the parts made by others and their licences.

## First start

1. Move `Ronin.app` to Applications and open it. Build it yourself on the Mac you use it on: a copy sent from another Mac is stopped by macOS until you allow it in System Settings, Privacy & Security.
2. The "Set up" page opens. Pick a brain there; use your own login or key. Voice, coding and the quick model are your choice too, and can wait.
3. macOS asks for Accessibility when he first uses an app. Without it he can't click or type. Screen Recording is only for looking at pictures of a window.

What you ask, and what is in the windows and files he works with, goes to the brain you picked and to nobody else, apart from the pages he opens and the services you connect.

**He is still being tested.** He can make mistakes, so don't let him work alone on things that matter. When something goes wrong, write down what you asked, what he did and what you expected, and leave out passwords and private text.

`app/share.sh` makes a copy for other people, without your server's address or the test modes, and stops if it finds either. It only makes the file; it sends nothing.

## Commands from your phone

There is no server in between: the phone talks straight to Ronin on your Mac, over your own [Tailscale](https://tailscale.com) network.

1. Have Tailscale on the Mac and the phone, signed in to the same network.
2. On the Mac: Settings, Phone, switch it on. If macOS asks whether Ronin may accept incoming connections, allow it.
3. Press "Connect a phone…" and point the phone's camera at the code. Any phone with a browser works, an iPhone too.
4. On Android you can take the app from that page. It adds speaking, and notifications with Yes, No and Stop. Android asks once whether the browser may install apps.

Ronin listens only on the Mac's Tailscale address, never on the Wi-Fi or the internet. Being in the network is not enough: every phone needs a code that works once, for five minutes, and then has a key of its own. You can remove a phone at any time. The Mac has to be awake, with Ronin open.

To build the Android app: `cd android && ./gradlew assembleRelease`, copy the result to `android/ronin.apk`, and the next `app/build.sh` puts it into Ronin. Without a signing key named in `android/local.properties` it is signed with your debug key.

## What is where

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

`app/bench/providers/run.py app/build-01` tests the brains against a pretend server. It needs no key or login.

`app/bench/tricks/` tests whether planted text can mislead him: `rules.py build-01/Ronin.app` checks the app's own rules in seconds, `run.py build-01/Ronin.app` does 30 real jobs with DeepSeek, one at a time.

`web/` and the `.mjs` files are early tries at a 3D face, no longer used.
