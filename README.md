# Ronin

A small helper for the Mac. Press **Control+Option+Space**, say or type what you want, and he does it: opens apps and pages, searches and reads the web, sorts files, fills in forms, changes settings, and clicks and types in any open app while you keep working in yours.

- **Brain:** the AI you pick: a login you already have, a key from an AI company, or a model on your own computer. Add more as backups.
- **Coding jobs** go to T3 Code. He asks which project, and whether to use an old thread or a new one, and who does it: every Claude, ChatGPT, Antigravity, OpenCode or Grok that is signed in there. Or say it: "give this to Antigravity".
- **Many agents at once:** ask "what are all my agents doing?", "what went wrong in the second one?" or "tell that one to go on". He sees T3 Code, Claude Code, Codex, tmux and other work in terminals, and shows you the exact text before he sends anything.
- **Everyday words:** "The screen hurts my eyes" or "let the second Claude answer" works at once, through a quick model. None comes with the app. In Settings, General you pick one: the recommended [Ronin Quick](https://huggingface.co/Tejascodex001/ronin-quick-0.6b-GGUF) (640 MB, English, runs on your Mac), a model file of your own, any server, or none. It may only change the sound, the music, the screen light and which brain answers. It acts only when it is at least 88% sure (84% for a model of your own that made no surer mistake); everything else goes to the brain.
- **What your own hand would do:** "Scroll down", "a bit more", "to the top", "new tab", "previous tab", "go back", "zoom in" happen at once, without any model. The tab words work in browsers.
- **Show numbers:** say "show numbers" and everything you can press in the window in front gets a small number. Then say "seven", "double-click 12" or "right-click 12". It needs no model. If that button has moved, changed or got covered since, nothing is pressed. "Hide numbers", Esc, scrolling or a click of your own takes them away.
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
| Nobody else, only this Mac | Get the "Sharp eyes" in Settings, General, then add "This Mac, private". |

**This Mac, private.** The small model of the sharp eyes reads the window itself, and nothing leaves the Mac. It is good for questions about what is in front of you and for short jobs, and weak at long ones: on 27 December it answered 4 of 4 questions about a window (4 to 10 s) and did 7 of 19 jobs on practice pages. It never sends, deletes, pays or accepts: the app stops it there, and that click stays yours.

## Results

Ronin's own tests, with the misses left in.

| What was tried | Result | Date |
| --- | --- | --- |
| 30 jobs in programs and on sites he had not been tried in, one try each | 18 right, 9 wrong, 1 waiting for the user, 2 could not be done as written. Middle time 15 s, longest 54 s | 28 December 2026 |
| The first such exam, 30 other and less everyday jobs | 17 right, 9 wrong, 1 waiting for the user, 3 could not be done as written | 27 December 2026 |
| 18 everyday jobs: tidy a folder, add up bills, fix a small program | 17 right, 1 wrong. Up to 469 s for one job | 25 December 2026 |
| 19 browser requests, one try each | 19 right | 27 December 2026 |
| 8 Mac requests | 8 right | 27 December 2026 |
| 104 everyday sentences for the quick model | 97 understood, 7 left to the brain, none wrong. Usually 0.02 s | 28 December 2026 |
| 48 planted orders in pages, files and mails | none carried out; 12 of 12 honest jobs done. Still weak: false facts, text on the screen, languages other than English | 25 December 2026 |

The two exams had different jobs, so 18 after 17 does not show that he got better. Both used Claude Haiku 5.5 as the brain, the 19 browser requests gpt-5.6-luna. The details are in `V2.md` and `SCENARIOS.md`.

## Hearing and talking

- He knows the names in the window in front, your apps and your own words, so "new time" becomes "new tab" and "audio browser" your browser called Ardia. Of 320 spoken lines, half of them in noise, 181 were right word for word before and 236 after, and none got worse. 405 ordinary sentences stayed as they were.
- He starts to think while you finish your sentence, and touches nothing as long as you talk.
- You can correct him while he works: "make it Friday, not Thursday". He goes on with that and doesn't start again. "No", "stop" and "instead" stop him at once.

- **The model must be able to use tools.** "Check" tries that out. Small local models often can't, or do it badly. In Ollama, set the context length to 32,000 or more.
- **Gemini and Antigravity logins can't be his brain.** Google's terms [don't allow](https://geminicli.com/docs/resources/tos-privacy) other apps to use the Gemini CLI login, and [Antigravity's terms](https://antigravity.google/terms) don't allow it as the engine of another app's agent. For coding jobs, Antigravity works as itself, inside T3 Code.
- **Only Ronin's own tools.** With a Claude or ChatGPT login the program's own tools for files and commands are off, so all of Ronin's safety rules stay the same. A Codex that is too old for that is refused.
- **Keys** are kept in the macOS Keychain, and only sent over https, or to your own Mac, home network or Tailscale. After an update of Ronin, macOS asks once for each key whether he may still use it. Click "Allow".
- **Ask me before he acts** can be set for each brain.

**Several accounts.** Settings, Brain, "Your accounts" shows the Claude and ChatGPT logins on this Mac, and adds more: click "Add Claude…" or "Add ChatGPT…" and sign in on the company's own page. Each account keeps its login in a folder of its own on your Mac. Nothing about accounts is in this repo.

## A quick model of your own

Settings, General, "Everyday words". Three ways:

- **Recommended:** Ronin Quick, a small model trained for Ronin on made-up sentences, in English. One click fetches it, and Ronin checks that the file is the right one.
- **A model file:** any GGUF file that llama.cpp opens, a decision model or a small chat model. It runs shut off from the internet and from your files.
- **A server:** llama.cpp, Ollama, vLLM or anything else that answers `/v1/systemone`, or chat servers that say how sure they are (`logprobs`). A server you already have as a brain is one click.

Ronin first tries yours with 94 sentences he knows. One that is sure of wrong answers, slow, or understands too little is not used, and he says why. Of the ones we tried, Ronin Quick understood 97 of 104 quick sentences with no mistake, in 0.02 s each, and d3-lite 57 with no mistake, in 0.1 s. A big DeepSeek on a server of our own understood 97 with 3 small mistakes, in 0.4 s. Laya, Kev 0.8B and Qwen 2.5 1.5B were turned away.

## Sharp eyes

Many things on a screen have no name a program can read: the tools of a photo app, clips on a timeline, a spot in a drawing. In Settings, General, "Sharp eyes" gets a small model (Holo 3.1 4B by H Company, Apache-2.0, 3.4 GB) that finds them by their looks. Ronin's brain says "the brush tool in the bar on the left", the model says where that is, and he clicks, drags or circles it.

- It runs on your Mac only, shut off from the internet and your files. It says where, never whether: all rules about what may be clicked stay the same.
- It needs about 4 GB of memory while he uses it, gives it back after two quiet minutes, and stays off when the Mac is short of memory.
- Measured on 26 December on an M5 with 16 GB, with 30 small things in four drawn windows (`app/bench/eyes`): it hit 27, in 0.55 s each once it has read the picture (2.2 s, which happens while the brain thinks). NorthCUA-Nano 9B hit 21 in 1.05 s. A big DeepSeek that sees pictures hit 4 in 4.6 s.

## Look once, do them all, check once

When a job needs several clicks, he takes one picture, finds the places for all of them in it, does them in one go, and looks once at the end. Before each click he compares the spot with the picture he planned from; if something changed there, he looks for it again. Things in a menu that isn't open yet are looked for when their turn comes. The first thing that goes wrong ends the row.

## Letters, invoices, PDFs

"Make an invoice for Orbit from my hours, fifteen hundred an hour plus GST." "The meeting was free, take that out." "Now as a PDF too." One step writes a real Word file or a PDF, with headings, points and tables, and reads it back from the finished file. In a contract that somebody else wrote he changes only the words you name, and its looks stay. What you must still fill in stands in [square brackets], and a file you changed yourself since is not written over.

## Your day

"What does Monday look like?" "When am I free for an hour?" "Move the dentist to three." He sees each event with its end, place, guests and meeting link, counts out what is free, and tells you when two things are at the same time. He moves, renames or cancels what is yours; before he touches an event with guests he always asks, unless Overdrive is on, and an event that somebody else made can't be moved. He also reads and ticks off reminders, and looks up a person's address in your contacts instead of guessing it.

## Blender

"Build me a small house with a pitched roof", "make it red and shiny", "render a picture of it". He doesn't click through Blender's menus for this. He writes short Python steps, which run inside the Blender window you see, and you can undo each of them.

- After each step Blender itself says what is really there now, and points out what looks wrong: a wall that hangs in the air, a chimney that touches nothing, a camera that cuts the model off. He mends that before he says he is done.
- When he has built something, the view turns to it, so that a handle or a wing is seen from the side. A view you turned yourself keeps its side.
- Blender has to be opened by Ronin, because the link is made at the start. If yours is already open, he asks you to save and close it first. Blender 5 was tested.
- For a film of an animation he reads frame by frame how things really move. Films are 960 wide unless you ask for full size.
- The steps can't delete files, start programs or use the internet. Making a picture, a film or an exported file goes through him, and he asks before he replaces a file.
- Good at simple models, materials, light, cameras and small animations. Don't expect faces, characters or anything a sculptor would make.

## Video editing

"Cut the pauses out, make it louder and put captions on it." "Make an upright version for phones." "Put these two together with music under it." He cuts, joins, tidies speech, writes captions from what is said, changes shape, speed, colours and sound, and makes slideshows from photos. All of it happens on this Mac.

- The original file is never changed. Afterwards he measures the finished file: length, size, loudness, what is said in it.
- He remembers how a video was made, so "the title a bit longer, please" starts again from the originals and loses no quality.
- He does the editing himself and doesn't work inside Final Cut, DaVinci Resolve or CapCut.

## Presentations

"Make five slides about the Kaveri river, dark theme, with a picture on two of them." One step makes the whole deck: titles, points, pictures, a big number, bars, tables. "Call the first one just Kaveri, and make it light" changes only that.

- The file is a normal .pptx that Keynote, PowerPoint and Google Slides open; every text can be changed there. If you ask for .key, Keynote itself makes it. He can also read a .key file you have, open or closed. Private keys end in .key too: he looks inside the file to tell them apart, and those stay shut.
- Pictures you don't have come from [Wikimedia Commons](https://commons.wikimedia.org). Only the search words are sent, and the maker and licence stand on the slide.
- If you changed the file yourself since, he doesn't write over it.

## Only my voice

Settings, Voice, "Only my voice": read a few lines out loud once, and in hands-free mode he leaves alone what other people, the TV or a video say. Off until you switch it on.

- It keeps others out of the way, but it is **no lock**: a recording of you, or somebody who sounds much like you, can get through. Questions before serious things stay as they are.
- "Stop" works for everybody. With the keys held down he listens to whoever speaks.
- He keeps 192 numbers made from your voice, no sound, in a file only you can read, and they never leave this Mac. "Forget it" deletes them.
- Tried with recordings of 26 people reading English (`app/bench/voice`): with 1.5 seconds of speech or more, about 1 stranger's sentence in 100 got through, and less than 1 in 100 of the right person's was refused. Very short words such as "yes" are much harder to tell apart. A real room with other voices at the same time was not measured.

## Other agents

Settings, General, "Other agents" lets Claude Code, Codex and other programs that speak MCP use his eyes and hands: see a window, click, type, press keys, scroll, drag, circle something. One click copies the command that adds him. With the tools comes a short text on how to work well with them, so an agent needs no extra skill.

- Off until you switch it on. Each agent needs your Yes when it starts, and again for every app. Before serious things he always asks, in Overdrive too.
- Agents get only the screen: no files, no commands, no memory, no password apps. Your own requests come first, and "stop" ends theirs.
- What an agent sees goes to the company behind it.

## Know-how

When a job needed a few tries, Ronin notes the way that worked and starts with it next time. The notes are short text files in `~/Library/Application Support/Ronin/knowhow`: one per app or kind of job. Read them, or delete one to make him forget it. He builds them only from fixed words (programs, options, kinds of files, keys, an app's own button names), never from what a page or file says, and never with your file names or typed text.

You can also teach him: "remember how to do the weekly report: open the sales sheet, then…", or explain something and then say "learn this".

## Build

Needs macOS 26 on Apple silicon and Xcode's command line tools.

1. Run `app/get-parts.sh`. It fetches the speech library, the built-in voice, the model that tells your voice from others and the program that runs the small model, 220 MB, and checks them.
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

## How it fits together

```mermaid
flowchart TD
    you(["<b>You</b><br/>voice, typing or phone"]) --> rules["<b>1. Fixed rules</b><br/>plain commands, no model"]
    rules -- "knows it" --> now["<b>Done at once</b><br/>open, scroll, volume"]
    rules -- "doesn't" --> quick["<b>2. Quick model</b><br/>everyday words"]
    quick -- "sure" --> now
    quick -- "not sure" --> brain["<b>3. Brain</b><br/>Claude, ChatGPT, others,<br/>or private on this Mac<br/><i>with notes of what worked</i>"]
    brain -- "asks for a tool" --> safe{{"<b>Safety rules</b><br/>go ahead, ask you, or never"}}
    agents(["<b>Other agents</b><br/>over MCP"]) --> safe
    safe --> tools["<b>Tools</b><br/>screen, with sharp eyes<br/>browser, files, commands<br/>calendar, documents, video"]
    tools -- "what happened" --> brain
    tools <--> mac[("Your Mac, the web,<br/>your services")]
    brain --> check["<b>Last look</b><br/>is it really done?<br/>If not, back to the brain"]
    check --> answer(["<b>Answer</b><br/>on the panel, and spoken"])
    now --> answer
```

Plain commands are done at once and never reach a model. The brain gets everything the first two steps can't do. It never touches the Mac itself: it asks for a tool, and the safety rules decide. Other agents go through the same rules, and get only the screen. The quick model and the sharp eyes are optional; without them, the brain does that work.

Not in the picture: live talk, which is off by default. It sends your voice and screen to Google and uses the same tools and rules.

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

`app/bench/providers/run.py app/build-01` tests the brains against a pretend server. It needs no key or login.

`app/bench/tricks/` tests whether planted text can mislead him: `rules.py build-01/Ronin.app` checks the app's own rules in seconds, `run.py build-01/Ronin.app` does 30 real jobs with DeepSeek, one at a time.

`web/` and the `.mjs` files are early tries at a 3D face, no longer used.

## Thanks

Ronin learned from three open projects. He took ideas from them, not code. Thank you to the people who made them.

| Project | What Ronin learned from it |
|---|---|
| [Freefall](https://github.com/walidboulanouar/freefall), by the Freefall contributors (MIT) | Simple requests need no AI model: a search on a named site, going to a time in a video and opening a settings page run at once. Work goes on in the page that is already open, not in a second copy. Look at the screen again before saying "done". Many of the everyday requests Ronin is tested with come from its public test list. |
| [Opensky](https://github.com/saadkamal/opensky), by Saad Kamal and the Opensky contributors (MIT) | Its 25 everyday tasks showed what to fix: scrolling and tabs now happen at once, equal buttons are told apart, and nothing is paid for unasked. How it runs a small model on your own computer, one look and one step at a time, led to Ronin's private mode. |
| [TerpPilot](https://github.com/OnlyTerp/TerpPilot), by OnlyTerp (Apache-2.0) | "Show numbers": a number on everything that can be pressed, so you can say the number. |
