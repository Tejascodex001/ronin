# Pick your brain

[← Back to the README](../README.md)

Open Settings, Brain, and click "Add a brain…". The first one in the list answers. If it can't be reached, the next one takes over, but only when nothing was done yet.

| What you have | What to do |
| --- | --- |
| Claude login | Install [Claude Code](https://code.claude.com) and sign in there once. For your own use only: Anthropic [doesn't allow](https://code.claude.com/docs/en/legal-and-compliance) an app to pass a Claude login on to other people. |
| ChatGPT login | Install [Codex](https://developers.openai.com/codex) and sign in there once. It counts towards the limits of your plan. |
| Gemini | Get a key from [Google AI Studio](https://aistudio.google.com/apikey). It has a free level, where Google may use what you send. |
| A key from OpenAI, Anthropic, OpenRouter, DeepSeek, Mistral, xAI, Groq or Together | Choose the company and paste the key. |
| Ollama, LM Studio, llama.cpp, vLLM | Start it and click "Look for models near me". It looks on this device and on your own computers in Tailscale. |
| Any other server that speaks the OpenAI way | Type its address. |
| Nobody else, only this device | Get the "Sharp eyes" in Settings, General, then add "This Mac, private". |

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/brains-dark.png">
  <img alt="The list of brains in Settings: a Claude or ChatGPT login, your own model, or a key from an AI company" src="images/brains-light.png" width="420">
</picture>

**One brain is enough.** If you add more, the first one does your everyday jobs, and for programming or long jobs he recommends a stronger one and asks you once. Settings, Coding can fix it. You can also just say it, with the names of your own brains:

- "switch to Claude", "switch model", "switch back": from now on, until this talk ends
- "use DeepSeek for this: …", "use Claude to fix the tests": only this job
- "use Claude for coding": always

When a login reaches its limit in the middle of a job, the next brain goes on from there.

## Good to know

- **Asking first is set for each brain.** "Ask me before he acts" can be "Never", "Only for serious things" (sending, buying, deleting, unusual commands) or "Always". Logins, company keys and "This Mac, private" start with "Only for serious things". Ollama, LM Studio and other servers you add start with "Never", so change it there if you want to be asked.
- **The model must be able to use tools.** "Check" tries that out. Small local models often can't, or do it badly. In Ollama, set the context length to 32,000 or more.
- **Gemini and Antigravity logins can't be his brain.** Google's terms [don't allow](https://geminicli.com/docs/resources/tos-privacy) other apps to use the Gemini CLI login, and [Antigravity's terms](https://antigravity.google/terms) don't allow it as the engine of another app's agent. If you use T3 Code, Antigravity can do coding jobs there, as itself.
- **Only Ronin's own tools.** With a Claude or ChatGPT login the program's own tools for files and commands are off, so all of Ronin's safety rules stay the same. A Codex that is too old for that is refused.
- **Keys** are kept in the macOS Keychain, and only sent over https, or to your own device, home network or Tailscale. After an update of Ronin, macOS asks once for each key whether he may still use it. Click "Allow".
- **Ask me before he acts** can be set for each brain.

## Several accounts

Settings, Brain, "Your accounts" shows the Claude and ChatGPT logins on this device, and adds more: click "Add Claude…" or "Add ChatGPT…" and sign in on the company's own page. Each account keeps its login in a folder of its own on your device. Nothing about accounts is in this repo.

## This Mac, private

The small model of the sharp eyes reads the window itself, and nothing leaves the device. It is good for questions about what is in front of you and for short jobs, and weak at long ones: on 27 December it answered 4 of 4 questions about a window (4 to 10 s) and did 7 of 19 jobs on practice pages. It never sends, deletes, pays or accepts: the app stops it there, and that click stays yours.
