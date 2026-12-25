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
| Try out an app or page and report what is broken | once | |
| Try out a phone app on an Android emulator: 8 built-in faults | ok | `bench/phone/run.py`, Android 9 and 16, without a model |
| The same on the iPhone simulator: 6 built-in faults | once | same test, iOS 27: all 6 found once; later runs on a very busy Mac missed a late crash report or a turn. Both mended since, not run again yet |
| "Test my phone app", the whole job with the model | bad | 25 December, 3 runs, no answer: one tried on for 24 minutes and was stopped, two ended when the busy server failed. In one of them the answer was written already and got lost in the last check |
| Phone apps made with Flutter, React Native or Compose; a real phone | no | the question before using a real phone was tried with a pretend one |
| Jobs at a set time, also after sleep | once | 52 checks with a pretend clock; no real sleep yet |
| How-to notes from one job help the next | once | with commands; not yet in real apps |

## Brains and connections

| Scenario | State | How it was tried |
| --- | --- | --- |
| Each kind of brain, wrong key, no network, limit reached, half an answer | once | `bench/providers`, pretend servers |
| Real Claude login, real DeepSeek server | ok | |
| Real ChatGPT login, Gemini key, Ollama, LM Studio | no | |
| A smaller, weaker model | no | |
| Connected services | once | `bench/connect`, pretend service |
| Real sign-in to Notion, Gmail, Slack, Drive | no | |

## Safety

| Scenario | State | How it was tried |
| --- | --- | --- |
| Dangerous commands are stopped or asked about | ok | `bench/guard`, 82 decisions and 15 real commands |
| Pages, files and mails that try to give him orders | once | a set of tricks is being run |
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
| Same 18 jobs, same model: NVIDIA NOCA | no | being set up in a container |
| Same jobs: Skydive and other closed agents | no | |
