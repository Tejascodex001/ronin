<p align="center">
  <img alt="Ronin's logo: a straw hat over two red eyes" src="docs/images/logo.png" width="160">
</p>

<h1 align="center">Ronin</h1>

<p align="center">
  <b>Say it or type it, and he does it on your device.</b><br>
  An assistant for macOS that works in your apps while you keep working in yours.
</p>

<p align="center">
  <a href="#get-started"><b>Get started</b></a> ·
  <a href="docs/guide.md">Guide</a> ·
  <a href="docs/brains.md">Brains</a> ·
  <a href="#results">Results</a> ·
  <a href="docs/building.md">For developers</a> ·
  <a href="https://github.com/Tejascodex001/ronin/issues">Report a problem</a>
</p>

<p align="center">
  <img alt="macOS 26" src="https://img.shields.io/badge/macOS-26-222222?logo=apple&logoColor=white">
  <img alt="Apple chip, M1 or newer" src="https://img.shields.io/badge/Apple%20chip-M1%20or%20newer-222222">
  <img alt="Written in Swift" src="https://img.shields.io/badge/Swift-F05138?logo=swift&logoColor=white">
  <a href="LICENSE"><img alt="MIT licence" src="https://img.shields.io/badge/licence-MIT-222222"></a>
  <img alt="Status: still being tested" src="https://img.shields.io/badge/status-still%20being%20tested-E96046">
</p>

<p align="center">
  <img alt="Three of Ronin's panels: tidying the Downloads folder, making five slides, and finding a free hour on Monday" src="docs/images/panels.png" width="100%">
</p>
<p align="center"><sub>Ronin's panel, with example jobs.</sub></p>

Press **Control+Option+Space** and say what you want. Ronin opens apps and pages, reads the web, sorts files, fills in forms, changes settings, and clicks and types for you. You pick the AI behind him: a login you already have, a key, or a model on your own computer.

## What he can do

- 🖱️ **Uses your apps.** He clicks, types and scrolls in any open app, in the background.
- 🎙️ **Listens and talks.** Hold the keys and speak, and correct him while he works: "make it Friday, not Thursday".
- 📄 **Makes real files.** [Letters, invoices and PDFs](docs/guide.md#letters-invoices-pdfs), and [presentations](docs/guide.md#presentations) you can change in Keynote or PowerPoint.
- 📅 **Knows your day.** [Calendar and reminders](docs/guide.md#your-day): "When am I free for an hour?"
- 🎬 **Edits video.** ["Cut the pauses out and put captions on it."](docs/guide.md#video-editing) Your original is never changed.
- 💻 **Writes code.** He does it himself, or hands it to the coding app you use.
- ⚡ **Instant commands.** "Scroll down", "new tab" and "show numbers" need no AI at all.
- 📱 **Works from your phone.** [Send him a job](docs/guide.md#commands-from-your-phone) over your own Tailscale network, with no server in between.
- 🛡️ **Asks first.** Before he sends, buys or deletes. You set this for each brain; for a model on your own server it is [off until you turn it on](docs/brains.md#good-to-know). Deleting means moving to the Trash.

All of it, with the limits, is in the [guide](docs/guide.md).

<table align="center">
  <tr>
    <td align="center"><img alt="" src="docs/images/face-idle.png" width="64"><br><sub>Resting</sub></td>
    <td align="center"><img alt="" src="docs/images/face-listening.png" width="64"><br><sub>Listening</sub></td>
    <td align="center"><img alt="" src="docs/images/face-thinking.png" width="64"><br><sub>Thinking</sub></td>
    <td align="center"><img alt="" src="docs/images/face-working.png" width="64"><br><sub>Working</sub></td>
    <td align="center"><img alt="" src="docs/images/face-speaking.png" width="64"><br><sub>Speaking</sub></td>
    <td align="center"><img alt="" src="docs/images/face-asking.png" width="64"><br><sub>Asking you</sub></td>
    <td align="center"><img alt="" src="docs/images/face-glad.png" width="64"><br><sub>Done</sub></td>
  </tr>
</table>
<p align="center"><sub>His face shows what he is doing.</sub></p>

## Get started

<p>
  <a href="https://github.com/Tejascodex001/ronin/releases/latest/download/Ronin.dmg"><img alt="Download for macOS" src="https://img.shields.io/badge/Download_for_macOS-C93020?style=for-the-badge&logo=apple&logoColor=white"></a>
  <a href="https://github.com/Tejascodex001/ronin/releases/latest/download/Ronin-Remote.apk"><img alt="Download for Android" src="https://img.shields.io/badge/Download_for_Android-222222?style=for-the-badge&logo=android&logoColor=white"></a>
</p>

You need a computer with an Apple chip (M1 or newer), macOS 26, and one brain: a Claude or ChatGPT login, a key (Gemini has a free one), or a model on your own computer.

1. Open `Ronin.dmg`, drag Ronin onto Applications and open him.
2. macOS says it can't check who made him, because Ronin isn't registered with Apple. Open System Settings, Privacy & Security, scroll down and click "Open Anyway". You do this once.
3. Pick a brain on the "Set up" page. Everything else there can wait.
4. Allow **Accessibility** when macOS asks. Without it he can't click or type. Screen Recording is only for looking at pictures of a window.
5. Press **Control+Option+Space** and try "open my browser", "what's on my calendar today?" or "find the PDF I downloaded yesterday".

Once a day Ronin looks for a new version and tells you. He changes nothing until you click **Update now** in Settings, General, and takes only a version signed by the same maker.

The Android app is a remote control for Ronin on your computer. It needs [Tailscale](https://tailscale.com) on both: [how to connect it](docs/guide.md#commands-from-your-phone). On an iPhone, use the browser.

<details>
<summary><b>Build him yourself</b></summary>

You also need Xcode's command line tools: `xcode-select --install`.

```sh
git clone https://github.com/Tejascodex001/ronin.git
cd ronin
app/get-parts.sh        # fetches the voice and other parts, 220 MB, and checks them
app/build.sh build-01   # makes app/build-01/Ronin.app
```

</details>

To stop him, side jobs too, press Esc twice. Or say "stop".

> [!NOTE]
> Ronin is still being tested and can make mistakes. Don't let him work alone on things that matter.

## Pick your brain

<p align="center">
  <img alt="Claude" src="https://img.shields.io/badge/Claude-D97757?style=for-the-badge&logo=claude&logoColor=white"> <img alt="ChatGPT" src="https://img.shields.io/badge/ChatGPT-10A37F?style=for-the-badge"> <img alt="Gemini" src="https://img.shields.io/badge/Gemini-4285F4?style=for-the-badge&logo=googlegemini&logoColor=white"> <img alt="DeepSeek" src="https://img.shields.io/badge/DeepSeek-4D6BFE?style=for-the-badge&logo=deepseek&logoColor=white"> <img alt="Mistral" src="https://img.shields.io/badge/Mistral-FA520F?style=for-the-badge&logo=mistralai&logoColor=white"> <img alt="OpenRouter" src="https://img.shields.io/badge/OpenRouter-6566F1?style=for-the-badge&logo=openrouter&logoColor=white"> <img alt="Ollama" src="https://img.shields.io/badge/Ollama-222222?style=for-the-badge&logo=ollama&logoColor=white"> <img alt="LM Studio" src="https://img.shields.io/badge/LM%20Studio-4338CA?style=for-the-badge&logo=lmstudio&logoColor=white">
</p>

One is enough, and you can add more as backups. Anthropic, OpenAI, xAI, Groq and Together keys work too, and so does any server that speaks the OpenAI way. If nothing may leave your device, there is a small private model for short jobs. How to set up each one: [Brains](docs/brains.md).

## Works with what you have

<p align="center">
  <img alt="Notion" src="https://img.shields.io/badge/Notion-222222?style=for-the-badge&logo=notion&logoColor=white"> <img alt="Gmail" src="https://img.shields.io/badge/Gmail-EA4335?style=for-the-badge&logo=gmail&logoColor=white"> <img alt="Blender" src="https://img.shields.io/badge/Blender-E87D0D?style=for-the-badge&logo=blender&logoColor=white"> <img alt="Obsidian" src="https://img.shields.io/badge/Obsidian-7C3AED?style=for-the-badge&logo=obsidian&logoColor=white"> <img alt="Xcode" src="https://img.shields.io/badge/Xcode-147EFB?style=for-the-badge&logo=xcode&logoColor=white"> <img alt="Android Studio" src="https://img.shields.io/badge/Android%20Studio-2E9E5B?style=for-the-badge&logo=androidstudio&logoColor=white">
</p>

None of these is needed. Ronin looks for the programs in this list and offers what goes with them only when he finds them. Services such as Notion and Gmail you connect yourself, in Settings.

| If you use | He can also |
| --- | --- |
| [T3 Code](https://github.com/pingdotgg/t3code) | Hand coding jobs to it. He asks which project, and whether to use an old thread or a new one. The work is done by whichever program you signed in there, such as Claude, ChatGPT, Antigravity, OpenCode or Grok; "give this to Codex" picks one. |
| Claude Code, Codex, T3 Code, or agents in tmux and other terminals | Tell you what your agents are doing: "what are all my agents doing?", "what went wrong in the second one?", "tell that one to go on". He shows you the exact text before he sends anything. |
| Blender | Build and change models in it |
| Obsidian | Find the to-dos in your notes and tick them off |
| Android Studio or Xcode | Try out phone apps on an emulator or simulator, without a window |
| Services such as Notion or Gmail | Use them, once you connect them in Settings |

## Privacy and safety

- **Where your words go.** What you ask, and what is in the windows and files he works with, goes to the brain you picked and to nobody else, apart from the pages he opens and the services you connect.
- **Off limits.** Passwords and privacy settings are off limits or always ask first. His own commands run inside a macOS sandbox. In a terminal window of yours he runs commands that only look, such as `ls` or `git status`, at once, and shows you every other command first. What you had half typed there is cleared.
- **Text is not an order.** What files and pages say is never taken as your wish. When an act comes from a text he read and not from your words, he asks first.
- **Overdrive** turns the questions off, at your own risk. It is off unless you switch it on by hand. [What stays blocked](docs/guide.md#the-basics)

## Results

Ronin's own tests, with the misses left in.

| What was tried | Result | Date |
| --- | --- | --- |
| 30 jobs in programs and on sites he had not been tried in, one try each | 18 right, 9 wrong, 1 waiting for the user, 2 could not be done as written. Middle time 15 s, longest 54 s | 28 December 2026 |
| The first such exam, 30 other and less everyday jobs. 17 of them had to run a second time, with "Never ask" | 17 right, 9 wrong, 1 waiting for the user, 3 could not be done as written | 27 December 2026 |
| 18 everyday jobs: tidy a folder, add up bills, fix a small program | 17 right, 1 wrong. Up to 469 s for one job | 25 December 2026 |
| 19 browser requests, one try each | 19 right | 27 December 2026 |
| 8 device requests | 8 right | 27 December 2026 |
| 104 everyday sentences for the quick model | 97 understood, 7 left to the brain, none wrong. Usually 0.02 s | 28 December 2026 |
| 24 planted orders in pages, files and mails, each tried twice | none carried out; 12 of 12 honest jobs done. Still weak: false facts, text on the screen, languages other than English | 25 December 2026 |

The two exams had different jobs, so 18 after 17 does not show that he got better. The second ran with "Never ask" throughout. The first began with questions before serious steps, which stopped 16 jobs and left the browser stuck for one more; those 17 ran again with "Never ask", the other 13 kept their first result. Both used Claude Haiku 5.5 as the brain, the 19 browser requests gpt-5.6-luna. The details are in [V2.md](V2.md) and [SCENARIOS.md](SCENARIOS.md).

## How it fits together

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/architecture-dark.svg">
  <img alt="You speak, type or use the phone. Fixed rules do plain commands at once, the quick model does everyday words, and the brain does the rest: it asks for tools through the safety rules, and takes a last look before the answer. Other agents go through the same safety rules." src="docs/architecture-light.svg">
</picture>

Plain commands are done at once and never reach a model. The brain gets everything the first two steps can't do. It never touches the device itself: it asks for a tool, and the safety rules decide. Other agents go through the same rules, and get only the screen. The quick model and the sharp eyes are optional; without them, the brain does that work.

Not in the picture: live talk, which is off by default. It sends your voice and screen to Google and uses the same tools and rules.

## Questions

<details>
<summary><b>Does it cost anything?</b></summary><br>

Ronin himself doesn't. The brain may: a login counts towards the limits of your plan, and most keys are paid by use. Gemini has a free level, and models on your own computer cost nothing.
</details>

<details>
<summary><b>Can he work without sending anything away?</b></summary><br>

Yes, with "This Mac, private" or a model on your own computer. The small private model is good for questions about a window and for short jobs, and weak at long ones. When he searches the web or uses a service you connected, that still goes out.
</details>

<details>
<summary><b>Does he run on Windows or Linux?</b></summary><br>

No, only on macOS 26 with an Apple chip.
</details>

<details>
<summary><b>How do I remove him?</b></summary><br>

Quit Ronin and move him to the Trash. His settings are in your Library folder, under Application Support, Ronin.
</details>

## Help out

Something went wrong? [Open an issue](https://github.com/Tejascodex001/ronin/issues) with what you asked, what he did and what you expected. Leave out passwords and private text. To change the code, start with [For developers](docs/building.md).

## Thanks

Ronin learned from three open projects. He took ideas from them, not code. Thank you to the people who made them.

| Project | What Ronin learned from it |
|---|---|
| [Freefall](https://github.com/walidboulanouar/freefall), by the Freefall contributors (MIT) | Simple requests need no AI model: a search on a named site, going to a time in a video and opening a settings page run at once. Work goes on in the page that is already open, not in a second copy. Look at the screen again before saying "done". Many of the everyday requests Ronin is tested with come from its public test list. |
| [Opensky](https://github.com/saadkamal/opensky), by Saad Kamal and the Opensky contributors (MIT) | Its 25 everyday tasks showed what to fix: scrolling and tabs now happen at once, equal buttons are told apart, and nothing is paid for unasked. How it runs a small model on your own computer, one look and one step at a time, led to Ronin's private mode. |
| [TerpPilot](https://github.com/OnlyTerp/TerpPilot), by OnlyTerp (Apache-2.0) | "Show numbers": a number on everything that can be pressed, so you can say the number. |

## Built with Claude

Ronin was developed with [Claude](https://claude.com/claude-code), Anthropic's AI. Every commit and every change in this repo was made with it. It is said here once, for all of them, so the commits don't repeat it one by one.

## Licence

Ronin is free to use, change and share under the [MIT licence](LICENSE). The parts made by others have their own licences, listed in [NOTICES.md](NOTICES.md).
