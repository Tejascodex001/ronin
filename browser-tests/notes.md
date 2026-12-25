# Browser checks

The only web page in this project is the one a phone shows to give Ronin commands (`app/remote/phone.html`). Ronin serves it himself.

## Start it

    FAST=1 app/build.sh build-x        # a test build
    python3 app/bench/remote/page.py app/build-x

The page is then at http://127.0.0.1:47910. This is a second Ronin with a folder of its own, no window and a pretend brain; the Ronin you use is not touched. A job says itself what the pretend brain answers: `please SCRIPT ["Hello"]`.
Ctrl-C ends it.

## Signing in

There is no password. Every check asks the test Ronin for a one-time code (`helpers.code()`).

## What can't be tried here

- Speaking, notifications and "Open in the Ronin app": they belong to the Android app. Tried in an emulator.
- The way over Tailscale: a test Ronin only listens on this Mac.
