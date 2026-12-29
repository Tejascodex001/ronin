# Ronin for Windows

Ronin is a desktop assistant. He sits on your screen as a small round icon:
drag him anywhere. Click him, or press **Ctrl+Alt+Space**, and type a request;
Enter sends it. Esc closes the card. To stop work, click **Stop** or press Esc
twice quickly. A right-click on him opens the menu, with **Settings**.

## Getting started

Build from source on Windows. Install stable Rust with the MSVC toolchain,
the C++ build tools and the Windows SDK. In this folder, run
`cargo build --release`. Start `target\release\ronin.exe`.

Try “volume 30”, “open Downloads” or “set a timer for five minutes”.
These work without a brain. Keep Ronin running for timers.

Once a day he looks for a new version and tells you. He changes nothing until
you click **Update now** on the page **General**, and takes only a version that
is signed by his maker. `sign-update.py` makes that signature.

For longer requests Ronin needs a brain. The first time, the settings open at
**Set up**. Choose one there: your Claude or ChatGPT login, a small free one
on this PC, a key from an AI company, or a model you run yourself. The logins
need Claude Code or OpenAI's Codex on the PC, and Ronin never sees your
password. The free one can stop halfway and go on later. In **Settings,
Brain** you can add more, or a second account of the same company. **Save**
tries a brain out first. With several brains you can say "switch to Claude 2",
"use DeepSeek for this", or "use Opus for hard jobs". Ronin tries brains in
order. If you want requests to stay on your PC, keep only the private brain in
the list. Web searches still go online.

## Talking to him

Hold Ctrl+Alt+Space and talk; let go and he begins. The first time, the
settings open at **Voice**, where you fetch a small speech model (about 200
MB, less on a weak PC). Your voice never leaves the PC. Say or type "keep
listening" and the microphone stays on until you say "stop listening". The
microphone on the card is green for as long as it is on. If he keeps getting a
name wrong, tell him how it is written.

## Commands from your phone

Install Tailscale on the PC and the phone and sign in to the same account. In
**Settings, Phone** switch on **Give commands from my phone**. Then click
**Connect a phone** and scan the picture. Whoever is connected can give
commands to this PC. Remove a lost phone on the same page.

## Files and programs

In **Settings, General** switch on **"Ask Ronin" in the menu of files**. Then
right-click any file or folder, choose **Ask Ronin** and write what you
want to know. On Windows 11 it stands under **Show more options**. You can
also drag files onto his card. With nothing written he tells you what
the file is.

He can install, update and remove programs through winget, the store for
programs that Windows brings along. He shows you who made a program and
where it comes from, and asks first.

## Research

Say **research what a heat pump costs, properly**. He runs several searches at
once, reads the best pages, looks again where something is thin or disputed, and
saves a report in Documents, *Ronin Research*. It links only to pages he really
read, and says what he could not find out.

## Your day

**Remind me on Friday at 9 to call the bank** brings up a note then, with
*Done*, *In 10 minutes* and *Tomorrow*. **What are my reminders?** lists them.

**When am I free this week?** needs your calendar. An Outlook installed on the PC
works by itself: he reads it, adds, moves and cancels events and looks up people.
For any other, paste its private link into Ronin once:

- Google Calendar on the web: Settings, your calendar, *Secret address in iCal format*
- Outlook on the web: Settings, Calendar, Shared calendars, publish, the ICS link
- iCloud: share the calendar publicly and copy the link

The link stays in Windows' password store and no AI sees it. With a link he can
only read; a new event opens filled in and you press Save.
**Forget my calendar** removes it.

## Connected services

Open **Settings, Connections**, or say "connect Notion". With a
connection he works faster in that app than by clicking; none is needed.
Notion, Todoist, Linear, Jira and others need one click: you sign in on their
own page and choose what he may do. Gmail, Google Drive, Slack, Asana, GitHub
and Zapier need a little setup once, and the page tells you how. You can also
add any service that speaks MCP, or a program on this PC that does.
What he sends, changes or deletes there he asks you first. Sign-ins stay in
Windows' Credential Manager and go only to the service they belong to.
**Disconnect** cancels the sign-in and deletes it.

## Coding, Blender and phone apps

With T3 Code on the PC, big coding jobs go there: say "let T3 Code fix the
login bug". He asks which project and thread, and shows you what he sends.
"How are my agents doing?" tells who waits, runs or failed. Who does it is set
in **Settings, Coding**, and there you also pick which brain does programming
and which does long jobs.

With Blender on the PC he can build in it: "make a low table in Blender".
With Android Studio's tools he can try out an Android app and tell you what
does not work.

Other agents, such as Claude Code or Codex, can use your PC through Ronin.
Switch it on in **Settings, General, Other agents**, copy the command and
paste it into a terminal. Each one needs your Yes when it starts and again for
every app.

## What did I do yesterday?

Ask **what did I work on this week?** and he tells it from the files you had
open, what you asked in T3 Code and, if you write programs, the commits under
your own name. What others
did in the same projects he keeps apart.

## He learns

After a job that worked he writes down which way it went, without your names
and texts, and starts with it the next time. Ask **what have you learned?**
or say **forget what you learned about Excel**.

Teach him yourself with **remember how to do the weekly report: open …**, or
say **learn this** right after you explained something.

## What to expect

Ronin can work with files, look up pages, use the clipboard and operate
controls in open windows. Some programs hide their controls. He cannot
control a window running as administrator from a normal session.
**Speak answers out loud** uses the voice on your PC.

**There is no sandbox on Windows.** Commands run with your permissions.
Ronin shows commands in full and asks first, except for a short list of
read-only commands and repeats you already approved for that request.
Read the whole question before saying Yes. In **Settings,
Safety** pick **Always** and he asks before anything he changes, or **Never**
and he asks only before unusual things. **Overdrive** there turns off every
question. It is off unless you switch it on, and then a wrong answer or a page
that tricks him can cost you files. A brain you use online can receive
text and pictures from the work you ask Ronin to do.

## Removing Ronin

In Settings, **General**, turn off **Open Ronin when I log in** and
**"Ask Ronin" in the menu of files**. **Delete the files** stands beside the
private brain, on the page **Brain**, and beside his hearing, on the page
**Voice**. Then quit Ronin from the menu of his icon.

Delete the executable and any build folder you no longer need. Remove
these items if you no longer want their contents.

- `%APPDATA%\Ronin` holds settings, remembered facts and brain preferences.
- `%LOCALAPPDATA%\Ronin\brain` holds downloaded files, partial downloads and cached instructions.
- `%LOCALAPPDATA%\Ronin\hearing` holds the speech model.
- `%APPDATA%\Ronin\ways` holds what he learned: which way worked in which program,
  and what you taught him. Names and texts of yours stay out of the first kind.
- Windows Credential Manager holds keys under `Ronin/<name>`. Remove them under Windows Credentials.
- `Ronin notes.md` in your Documents folder holds your notes. Keep a copy if you need them.

Removing Ronin does not undo changes he made to your files.
