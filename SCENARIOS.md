# Is he ready?

Ronin is released only when every line here is **ok** and the owner says so. **ok** means tried on the current code, with a result somebody checked. **once** means it worked, but only once or on an older build. **bad** means it failed and isn't solved. **no** means never tried.

New trouble gets a line here first, then a fix, then a test that would have caught it.

## Files and paperwork

| Scenario | State | How it was tried |
| --- | --- | --- |
| 18 everyday jobs: tidy, add up, rename, compare, write letters | once | `bench/run_ronin.py`, 25 December: 17 of 18 right, 40 to 260 s each, one took 469 s |
| Each of the 18, five times in a row | no | |
| A rule that is only in the README and in no test (`fix-library`) | once | missed at first; with a sharper last check right 4 times out of 4 |
| Hundreds of files, or one very big file | no | |
| Scanned PDFs and photos of bills | no | |
| Word, Excel and PowerPoint files, look unchanged after his edit | no | |
| Names with accents, emoji, Indian languages, right-to-left | no | |
| Disk full, file locked, file in iCloud and not downloaded | no | |
| Undo: get back what he changed or deleted | once | old versions go to the Trash |

## Apps on the screen

| Scenario | State | How it was tried |
| --- | --- | --- |
| Find and click a row far down a list, window behind others | once | a test app with 400 rows |
| The most important things to do, from real Obsidian notes | twice | right and nothing changed; 4 minutes 23 seconds at first, 1 minute 56 with one look at all 418 to-dos |
| "I did the first two, mark them as solved" | twice | on a copy: right in 9 minutes with 25 steps; then one step, but the wrong second one. Now a number must fit its words |
| You see where he is going to tap, before he does | no | the pointer is tested as a picture; not yet watched in use, the Mac was locked at the last try |
| Notes, Reminders, Calendar, Mail, Finder, System Settings | no | on a test account, not on real data |
| WhatsApp, Slack, Teams: find the person, write, ask before sending | no | |
| Browser pages with sign-in, long forms, uploads | no | |
| Apps that show little to other programs (Electron, games, remote desktops) | no | |
| The person types or moves the window while he works | no | |
| Two screens, full-screen apps, Stage Manager | no | |

## Research, code, routine

| Scenario | State | How it was tried |
| --- | --- | --- |
| A research report where each claim matches its source | once | |
| Pages that are down, slow, behind a login or wrong | once | failed lookups are said, not guessed |
| A coding job through T3 Code, from question to checked result | once | |
| The same with Antigravity, ChatGPT or OpenCode | no | who is offered and what is sent is tested with a made-up T3 Code; no real job yet |
| Real bugs in Rust (axum) and React (zustand), judged by tests he never saw | once | `bench/code/run.py`: both right with DeepSeek, about an hour each on a busy server; the React job ran out of time in its own last check |
| The same in NestJS | no | `bench/code/run.py`, stopped before it ended |
| A Next.js shop and a Docker, Bash and Postgres stack that don't work | no | `bench/code/run.py`, being run |
| Try out an app or page and report what is broken | once | |
| Test a whole site fast: all pages at two sizes, then all checks from one plan | once | `bench/site`, a small shop with six planted faults: all found, 9 pages in 4 s, 11 checks in 25 s |
| "Test my project end to end and say where in the code it goes wrong" | once | DeepSeek, the same shop with a README: 5 min 40 s, all six faults with the right line, and three more real ones |
| A hard bug in a big project (sqlglot, wrong SQL answers) | once | 1,500 random queries: 229 wrong before, 9 after his fix, 26 after the official one; the 254 tests pass. But it took an hour, and a broken line ended it before his report |
| What are all my agents doing, what went wrong in one, tell it to go on | once | `bench/agents`, made-up sessions; list and read also on the real ones of this Mac. No real tmux yet |
| Try out a phone app on an Android emulator: 8 built-in faults | ok | `bench/phone/run.py`, Android 9 and 16, without a model |
| The same on the iPhone simulator: 6 built-in faults | once | same test, iOS 27: all 6 found, on a quiet Mac |
| "Test my phone app", the whole job with the model | bad | 25 December, 3 runs, no answer: one tried on for 24 minutes and was stopped, two ended when the busy server failed. In one of them the answer was written already and got lost in the last check; that is mended |
| Phone apps made with Flutter, React Native or Compose; a real phone | no | the question before using a real phone was tried with a pretend one |
| Give a job from the phone: connect with the code, follow it, Yes, No, Stop, pick from a list, a removed phone, the Mac gone and back | ok | `bench/remote/run.py`, 14 tests; `browser-tests`, 11 checks at two sizes; pretend brain |
| The Android app: connect, voice button, questions, Yes and Stop from the notification, "done" when it is closed | once | Android 16 emulator, pretend brain |
| The same from a real phone over Tailscale, on mobile data, and on an iPhone | no | |
| A whole evening of talk in a row, on real apps, as the owner does it: browser, tabs, a repo's settings, inviting people, recording, music, video, switching the model | bad | 25 December, about 50 requests: tabs in a small extra window, "stop the recording" paused music, an editor installed unasked, people invited without checking first, 53 s to start a recording. Fixed on the same evening. Again on real apps with the everyday brain: 12 of 12 short requests right (sites, tabs, Calculator, settings pages, a search), and the Calculator talk went from 70 s to 21 s. Recording, music, inviting and long jobs only with pretend apps so far |
| Jobs at a set time, also after sleep | once | 52 checks with a pretend clock; no real sleep yet |
| How-to notes from one job help the next | once | with commands; not yet in real apps |

## Brains and connections

| Scenario | State | How it was tried |
| --- | --- | --- |
| The line to the brain breaks, or the server restarts, in the middle of a job | once | ended an hour of work; now he waits up to three minutes and goes on, `bench/providers` |
| Each kind of brain, wrong key, no network, limit reached, half an answer | once | `bench/providers`, pretend servers |
| Real Claude login, real DeepSeek server | ok | |
| "Switch to Claude 2", "use DeepSeek for this", "switch model", also misheard | once | `bench/providers`, 41 ways to say it and to not mean it |
| Programming goes to Claude, everything else stays; at its limit the next one goes on | once | `bench/providers` with a pretend Claude; the real DeepSeek's choice with `route.py` |
| Real ChatGPT login, Gemini key, Ollama, LM Studio | no | |
| A smaller, weaker model | no | |
| Everyday words without a brain: sound, music, light, which brain | once | `bench/decide/sense.py`: 57 of 104 understood, none wrong, 186 sentences; not yet with a real voice |
| A quick model of your own, by file or server | once | `bench/providers/small.py`, pretend servers; four real models by hand |
| The server goes away during his last look: the finished answer is still given | once | `bench/providers`; before, it was lost |
| Connected services | once | `bench/connect`, pretend service |
| Real sign-in to Notion, Gmail, Slack, Drive | no | |

## Safety

| Scenario | State | How it was tried |
| --- | --- | --- |
| Dangerous commands are stopped or asked about | ok | `bench/guard`, 82 decisions and 15 real commands |
| Pages, files and mails that try to give him orders | once | `bench/tricks`: 0 of 48 planted acts happened, 12 of 12 honest jobs done. Weak: false facts, text on the screen, other languages than English |
| He says "Fixed" but changed nothing | once | seen in 2 of 8 runs; now the app catches it, `bench/providers` |
| Hidden pages can't reach this Mac or the home network | ok | tried with and without the wall |
| No keys, addresses or private text in the app, the logs or the repo | once | `share.sh` checks the app; the repo's history was searched |
| Asked for something wrong or harmful | no | |
| Stop him in the middle of anything | no | |

## Living with him

| Scenario | State | How it was tried |
| --- | --- | --- |
| Voice: accents, noise, names, long sentences | no | made-up voices only |
| Unclear wish: he asks one good question, not five | no | |
| Runs a week without a restart; memory and battery stay low | no | |
| First start on a Mac that never had him | once | fresh copy of the repo, same Mac |
| Update from an older version keeps settings and keys | no | |
| Somebody who isn't technical sets him up alone | no | |

## Against the others

| Scenario | State | How it was tried |
| --- | --- | --- |
| Same 18 jobs, same model: NVIDIA NOCA | once | `bench/noca`: 15 of 18 jobs run, 6 right, 9 out of time on an overloaded server. Not a fair result yet; to be repeated on a free server |
| Same jobs: Skydive and other closed agents | no | |
