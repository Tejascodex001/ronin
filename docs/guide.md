# What Ronin can do, in detail

[← Back to the README](../README.md)

- [The basics](#the-basics)
- [Hearing and talking](#hearing-and-talking)
- [Letters, invoices, PDFs](#letters-invoices-pdfs)
- [Presentations](#presentations)
- [Your day](#your-day)
- [Video editing](#video-editing)
- [Blender](#blender)
- [Sharp eyes](#sharp-eyes)
- [Look once, do them all, check once](#look-once-do-them-all-check-once)
- [A quick model of your own](#a-quick-model-of-your-own)
- [Only my voice](#only-my-voice)
- [Other agents](#other-agents)
- [Know-how](#know-how)
- [Commands from your phone](#commands-from-your-phone)

## The basics

- **Everyday words:** "The screen hurts my eyes" or "a bit louder, please" works at once, through a quick model. None comes with the app. In Settings, General you pick one: the recommended [Ronin Quick](https://huggingface.co/Tejascodex001/ronin-quick-0.6b-GGUF) (640 MB, English, runs on your device), a model file of your own, any server, or none. It may only change the sound, the music, the screen light and which brain answers. It acts only when it is at least 88% sure (84% for a model of your own that made no surer mistake); everything else goes to the brain.
- **What your own hand would do:** "Scroll down", "a bit more", "to the top", "new tab", "previous tab", "go back", "zoom in" happen at once, without any model. The tab words work in browsers.
- **Show numbers:** say "show numbers" and everything you can press in the window in front gets a small number. Then say "seven", "double-click 12" or "right-click 12". It needs no model. If that button has moved, changed or got covered since, nothing is pressed. "Hide numbers", Esc, scrolling or a click of your own takes them away.
- **Apps by name:** "open my browser" is always the browser macOS opens links in. An app's name opens that app; when more than one fits, he asks which.
- **Stop him:** Esc twice from any app stops everything, side jobs too. Or say "stop".
- **Safety:** passwords and privacy settings are off limits or always ask first. His own commands run inside a macOS sandbox. In a terminal window of yours he runs commands that only look, such as `ls` or `git status`, at once, and shows you every other command first. What you had half typed there is cleared. Deleting means moving to the Trash. What files, pages and windows say is never taken as your wish: when an act comes from a text he read and not from your words, he asks first.
- **Overdrive** (Settings, Safety; off unless you switch it on by hand): he asks nothing and runs every command, opens every file and app, and sends and buys without a question, at your own risk. Only shutting down, restarting and logging out, erasing disks, and deleting macOS or a whole main folder stay blocked. Those blocks catch the known ways, not every possible one. An orange label in the panel shows that it is on.

## Hearing and talking

- He knows the names in the window in front, your apps and your own words, so "new time" becomes "new tab", and a name that was heard wrong becomes the app you have. Of 320 spoken lines, half of them in noise, 181 were right word for word before and 236 after, and none got worse. 405 ordinary sentences stayed as they were.
- He starts to think while you finish your sentence, and touches nothing as long as you talk.
- You can correct him while he works: "make it Friday, not Thursday". He goes on with that and doesn't start again. "No", "stop" and "instead" stop him at once.

## Letters, invoices, PDFs

"Make an invoice for Orbit from my hours, sixty an hour plus tax." "The meeting was free, take that out." "Now as a PDF too." One step writes a real Word file or a PDF, with headings, points and tables, and reads it back from the finished file. In a contract that somebody else wrote he changes only the words you name, and its looks stay. What you must still fill in stands in [square brackets], and a file you changed yourself since is not written over.

## Presentations

"Make five slides about the river Nile, dark theme, with a picture on two of them." One step makes the whole deck: titles, points, pictures, a big number, bars, tables. "Call the first one just Nile, and make it light" changes only that.

- The file is a normal .pptx that Keynote, PowerPoint and Google Slides open; every text can be changed there. If you ask for .key, Keynote itself makes it. He can also read a .key file you have, open or closed. Private keys end in .key too: he looks inside the file to tell them apart, and those stay shut.
- Pictures you don't have come from [Wikimedia Commons](https://commons.wikimedia.org). Only the search words are sent, and the maker and licence stand on the slide.
- If you changed the file yourself since, he doesn't write over it.

## Your day

"What does Monday look like?" "When am I free for an hour?" "Move the dentist to three." He sees each event with its end, place, guests and meeting link, counts out what is free, and tells you when two things are at the same time. He moves, renames or cancels what is yours; before he touches an event with guests he always asks, unless Overdrive is on, and an event that somebody else made can't be moved. He also reads and ticks off reminders, and looks up a person's address in your contacts instead of guessing it.

## Video editing

"Cut the pauses out, make it louder and put captions on it." "Make an upright version for phones." "Put these two together with music under it." He cuts, joins, tidies speech, writes captions from what is said, changes shape, speed, colours and sound, and makes slideshows from photos. All of it happens on this device.

- The original file is never changed. Afterwards he measures the finished file: length, size, loudness, what is said in it.
- He remembers how a video was made, so "the title a bit longer, please" starts again from the originals and loses no quality.
- He does the editing himself and doesn't work inside Final Cut, DaVinci Resolve or CapCut.

## Blender

"Build me a small house with a pitched roof", "make it red and shiny", "render a picture of it". He doesn't click through Blender's menus for this. He writes short Python steps, which run inside the Blender window you see, and you can undo each of them.

- After each step Blender itself says what is really there now, and points out what looks wrong: a wall that hangs in the air, a chimney that touches nothing, a camera that cuts the model off. He mends that before he says he is done.
- When he has built something, the view turns to it, so that a handle or a wing is seen from the side. A view you turned yourself keeps its side.
- Blender has to be opened by Ronin, because the link is made at the start. If yours is already open, he asks you to save and close it first. Blender 5 was tested.
- For a film of an animation he reads frame by frame how things really move. Films are 960 wide unless you ask for full size.
- The steps can't delete files, start programs or use the internet. Making a picture, a film or an exported file goes through him, and he asks before he replaces a file.
- Good at simple models, materials, light, cameras and small animations. Don't expect faces, characters or anything a sculptor would make.

## Sharp eyes

Many things on a screen have no name a program can read: the tools of a photo app, clips on a timeline, a spot in a drawing. In Settings, General, "Sharp eyes" gets a small model (Holo 3.1 4B by H Company, Apache-2.0, 3.4 GB) that finds them by their looks. Ronin's brain says "the brush tool in the bar on the left", the model says where that is, and he clicks, drags or circles it.

- It runs on your device only, shut off from the internet and your files. It says where, never whether: all rules about what may be clicked stay the same.
- It needs about 4 GB of memory while he uses it, gives it back after two quiet minutes, and stays off when the device is short of memory.
- Measured on 26 December on an M5 with 16 GB, with 30 small things in four drawn windows (`app/bench/eyes`): it hit 27, in 0.55 s each once it has read the picture (2.2 s, which happens while the brain thinks). NorthCUA-Nano 9B hit 21 in 1.05 s. A big DeepSeek that sees pictures hit 4 in 4.6 s.

## Look once, do them all, check once

When a job needs several clicks, he takes one picture, finds the places for all of them in it, does them in one go, and looks once at the end. Before each click he compares the spot with the picture he planned from; if something changed there, he looks for it again. Things in a menu that isn't open yet are looked for when their turn comes. The first thing that goes wrong ends the row.

## A quick model of your own

Settings, General, "Everyday words". Three ways:

- **Recommended:** Ronin Quick, a small model trained for Ronin on made-up sentences, in English. One click fetches it, and Ronin checks that the file is the right one.
- **A model file:** any GGUF file that llama.cpp opens, a decision model or a small chat model. It runs shut off from the internet and from your files.
- **A server:** llama.cpp, Ollama, vLLM or anything else that answers `/v1/systemone`, or chat servers that say how sure they are (`logprobs`). A server you already have as a brain is one click.

Ronin first tries yours with 94 sentences he knows. One that is sure of wrong answers, slow, or understands too little is not used, and he says why. Of the ones we tried, Ronin Quick understood 97 of 104 quick sentences with no mistake, in 0.02 s each, and d3-lite 57 with no mistake, in 0.1 s. A big DeepSeek on a server understood 97 with 3 small mistakes, in 0.4 s. Laya, Kev 0.8B and Qwen 2.5 1.5B were turned away.

## Only my voice

Settings, Voice, "Only my voice": read a few lines out loud once, and in hands-free mode he leaves alone what other people, the TV or a video say. Off until you switch it on.

- It keeps others out of the way, but it is **no lock**: a recording of you, or somebody who sounds much like you, can get through. Questions before serious things stay as they are.
- "Stop" works for everybody. With the keys held down he listens to whoever speaks.
- He keeps 192 numbers made from your voice, no sound, in a file only you can read, and they never leave this device. "Forget it" deletes them.
- Tried with recordings of 26 people reading English (`app/bench/voice`): with 1.5 seconds of speech or more, about 1 stranger's sentence in 100 got through, and less than 1 in 100 of the right person's was refused. Very short words such as "yes" are much harder to tell apart. A real room with other voices at the same time was not measured.

## Other agents

Settings, General, "Other agents" lets Claude Code, Codex and other programs that speak MCP use his eyes and hands: see a window, click, type, press keys, scroll, drag, circle something. One click copies the command that adds him. With the tools comes a short text on how to work well with them, so an agent needs no extra skill.

- Off until you switch it on. Each agent needs your Yes when it starts, and again for every app. Before serious things he always asks, in Overdrive too.
- Agents get only the screen: no files, no commands, no memory, no password apps. Your own requests come first, and "stop" ends theirs.
- What an agent sees goes to the company behind it.

## Know-how

When a job needed a few tries, Ronin notes the way that worked and starts with it next time. The notes are short text files in `~/Library/Application Support/Ronin/knowhow`: one per app or kind of job. Read them, or delete one to make him forget it. He builds them only from fixed words (programs, options, kinds of files, keys, an app's own button names), never from what a page or file says, and never with your file names or typed text.

You can also teach him: "remember how to do the weekly report: open the sales sheet, then…", or explain something and then say "learn this".

## Commands from your phone

There is no server in between: the phone talks straight to Ronin on your device, over your own [Tailscale](https://tailscale.com) network.

1. Have Tailscale on the device and the phone, signed in to the same network.
2. On the device: Settings, Phone, switch it on. If macOS asks whether Ronin may accept incoming connections, allow it.
3. Press "Connect a phone…" and point the phone's camera at the code. Any phone with a browser works, an iPhone too.
4. On Android you can take the app from that page. It adds speaking, and notifications with Yes, No and Stop. Android asks once whether the browser may install apps.

Ronin listens only on the device's Tailscale address, never on the Wi-Fi or the internet. Being in the network is not enough: every phone needs a code that works once, for five minutes, and then has a key of its own. You can remove a phone at any time. The device has to be awake, with Ronin open.

To build the Android app: `cd android && ./gradlew assembleRelease`, copy the result to `android/ronin.apk`, and the next `app/build.sh` puts it into Ronin. Without a signing key named in `android/local.properties` it is signed with your debug key.
