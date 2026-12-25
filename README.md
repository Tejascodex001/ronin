# Ronin

A small helper for the Mac. Press **Control+Option+Space**, say or type what you want, and he does it: opens apps and pages, searches and reads the web, sorts files, fills in forms, changes settings, and clicks and types in any open app while you keep working in yours.

- **Brain:** the AI you pick: a login you already have, a key from an AI company, or a model on your own computer. Add more as backups.
- **Coding jobs** go to T3 Code. He asks which project, and whether to use an old thread or a new one.
- **Many agents at once:** ask "what are all my agents doing?", "what went wrong in the second one?" or "tell that one to go on". He sees T3 Code, Claude Code, Codex, tmux and other work in terminals, and shows you the exact text before he sends anything.
- **Everyday words:** "I can barely hear it" or "let the second Claude answer" works at once, through a small model on your Mac (Settings, General; 1.1 GB, fetched when you click). It may only change the sound, the music, the screen light and which brain answers, and it acts only when it is at least 84% sure. Everything else goes to the brain.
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
- **Gemini and Antigravity logins are not offered.** Google's terms [don't allow](https://geminicli.com/docs/resources/tos-privacy) other apps to use the Gemini CLI login, and [Antigravity's terms](https://antigravity.google/terms) don't allow it as the engine of another app's agent.
- **Only Ronin's own tools.** With a Claude or ChatGPT login the program's own tools for files and commands are off, so all of Ronin's safety rules stay the same. A Codex that is too old for that is refused.
- **Keys** are kept in the macOS Keychain, and only sent over https, or to your own Mac, home network or Tailscale. After an update of Ronin, macOS asks once for each key whether he may still use it. Click "Allow".
- **Ask me before he acts** can be set for each brain.

**Several accounts.** Settings, Brain, "Your accounts" shows the Claude and ChatGPT logins on this Mac, and adds more: click "Add Claude…" or "Add ChatGPT…" and sign in on the company's own page. Each account keeps its login in a folder of its own on your Mac. Nothing about accounts is in this repo.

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
2. Pick a brain in Settings, Brain. Use your own login or key.
3. macOS asks for Accessibility when he first uses an app. Without it he can't click or type. Screen Recording is only for looking at pictures of a window.

What you ask, and what is in the windows and files he works with, goes to the brain you picked and to nobody else, apart from the pages he opens and the services you connect.

**He is still being tested.** He can make mistakes, so don't let him work alone on things that matter. When something goes wrong, write down what you asked, what he did and what you expected, and leave out passwords and private text.

`app/share.sh` makes a copy for other people, without your server's address or the test modes, and stops if it finds either. It only makes the file; it sends nothing.

## What is where

| File | What it does |
| --- | --- |
| `Ronin.swift` | The panel's logic, instant commands, questions to you |
| `Brain.swift` | A job from question to answer, and who takes over |
| `Providers.swift`, `BrainPage.swift` | The list of brains, and its page in Settings |
| `Switch.swift` | Which brain does what, and "switch to…" |
| `Logins.swift` | Several accounts with the same company: adding, signing in, removing. Tests, with pretend programs: `app/bench/providers/logins.py app/build-01` |
| `Sense.swift` | The small model for everyday words. Tests: `app/bench/decide/sense.py app/build-01/Ronin.app`, and `names.py` there for the names of apps |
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
| `Knowhow.swift` | What worked in earlier jobs, and how-tos you teach him |
| `Connect.swift`, `ConnectWire.swift`, `ConnectSign.swift`, `ConnectView.swift` | Services you connect, such as Notion or Gmail (MCP): the two tools for the brain, the talk with a service, signing in, the page in Settings. Tests: `app/bench/connect/run.py app/build-01` |

`app/bench/providers/run.py app/build-01` tests the brains against a pretend server. It needs no key or login.

`app/bench/tricks/` tests whether planted text can mislead him: `rules.py build-01/Ronin.app` checks the app's own rules in seconds, `run.py build-01/Ronin.app` does 30 real jobs with DeepSeek, one at a time.

`web/` and the `.mjs` files are early tries at a 3D face, no longer used.
