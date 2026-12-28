# Proofs and Exhaustive Checks for Ronin for Windows

The whole app cannot be proven. Windows, other programs, the filesystem, the network, and a language model cannot be proven either.

This file covers only small decision functions inside `src/`. A test on samples is never called a proof. Only Kani results with `VERIFICATION:- SUCCESSFUL` and no unwinding failures are called **proved**.

Tests and Kani harnesses live in `src/proofs.rs`. Run them from `windows/`:

- Unit tests: `CARGO_TARGET_DIR=target/helium /opt/homebrew/bin/rustup run stable cargo test proofs`
- Windows type-check: `CARGO_TARGET_DIR=target/helium /opt/homebrew/bin/rustup run stable cargo check --tests --target x86_64-pc-windows-msvc`
- Kani proofs: `CARGO_TARGET_DIR=target/helium-kani cargo kani --harness <name>`

Kani v0.69.0 installed and ran on this Mac (`aarch64-apple-darwin`). CBMC handles the small regex-free functions quickly; functions that use `fancy-regex` or heavy `std::str`/`Path` lowering either cannot be lowered or time out.

## Summary Table

| Area | Statement | Method | Result |
| --- | --- | --- | --- |
| `local::choose` | Exact threshold spec and monotonicity for all `m1 <= m2: u64`, `c1 <= c2: usize`. | **Proved** by Kani (`kani_local_choose_spec_and_monotone`, 0.25 s CBMC). | Proved |
| `local::adds` | `adds(h, n) == (h.len() >= 2 && n.len() > h.len() && n.starts_with(h))` for all `u64` slices of length `0..=4`. | **Proved** by Kani (`kani_local_adds_spec`, 3.97 s CBMC, `unwind(34)`). Also exhaustively checked in `local.rs` on `121 × 121 = 14,641` short lists over `{0, 1, 2}`, plus `5,000` seeded random tests up to length 12. | Proved (up to length 4) |
| `text::last` | Never panics; returns a valid UTF-8 suffix of length `<= n`; returns all of `s` when `n >= s.len()`. | **Proved** by Kani (`kani_text_last_bounds`, 24.36 s CBMC) for all valid UTF-8 strings up to 6 bytes and all `n: usize`. Also exhaustively checked with maximality on `1,555` strings. | Proved (up to 6 bytes) |
| `text::first` | Never panics; returns a valid UTF-8 prefix of `s.chars().count().min(n)` scalar values. | **Exhaustively checked** on all `1,555` strings of length `0..=4` over `{'a', 'é', '\u{0301}', '€', 'ह', '😀'}` and every `n` in `0..=s.len()+2`. Kani (`kani_text_first_bounds`, 4-byte bound) timed out after 60 s. | Exhaustively checked (stated set) |
| `screen::Seen::new` | No number used twice; `at` and `nums` match; only enabled working/writing items get numbers; `next` never decreases; a number never moves to a different `(kind, name, writes)` control across a sequence. | **Exhaustively checked** on all `31^3 = 29,791` sequences of length 3 from all `31` looks of length `0..=2` over 5 item templates. | Exhaustively checked (stated set) |
| `screen::closing` | Whenever `Ok(v)` is returned, `v` is non-empty, every window shares exact `exe` and `app`, every window comes from `l`, and every window matches the query. | **Exhaustively checked** on all `2^6 = 64` subsets of 6 windows × `15` queries (`960` cases). | Exhaustively checked (stated set) |
| `fetch::safe` | Matches the intended path-safety rules (no `\`, `:`, `\0`, no empty/`.`/`..` segment, no trailing space or dot, no Windows device stem). | **Exhaustively checked** on `754` structured 1–2 segment names over 26 segments plus `33` attack vectors and `4` valid names. Kani (`kani_fetch_safe_invariants`, 6-byte ASCII bound) timed out after 45 s. | Exhaustively checked (stated set) |
| `guard::reads` | No dangerous combination in the test matrix is accepted as read-only; no `Verdict::Block` or `Verdict::Ask` case tested is accepted; all ASCII control chars inside a command and listed Unicode look-alike signs are rejected. | **Sampled / systematic matrix** (`13,630` asserted combinations: `13,100` separator combos + `504` wrapper combos + `26` extra cases), plus `127 × 2` inside-command ASCII control checks and `22` Unicode checks. | Sampled (matrix) |
| `guard::verdict` | Blocks tested obfuscations, extra `cmd`/`start` flags, `-Command:`, `&('run'+'as')`, Unicode hyphens `U+2010..U+2015`/`U+2212`, commit message substitutions, and strings `> 60,000` bytes. | **Sampled / systematic matrix** (`221` prefix × blocked combos + `17` uppercase + `6` commit + `6` backtick/subshell commit + `14` cmd/start/flag + `10` paren call + `7` Unicode hyphen + `1` length limit). | Sampled (matrix) |
| `guard::runs` | Flags all `62` listed executable extensions across case, trailing dot/space, ADS, dotfile, and Windows backslash-path variants; leaves `15` plain/document names false. | **Sampled / systematic matrix** (`62 × 8 = 496` base variants + `6` Windows-path variants + `15` safe names). Kani (`kani_guard_runs_no_panic_and_ads`, 6-byte ASCII bound) timed out after 45 s. | Sampled (matrix) |
| `screen::serious`, `grave`, `person`, `closed`, `command_like` | Every `grave` word is `serious`; `clear search` exemption never hides a `grave` verb; `closed` is case-insensitive; `command_like` catches hyphenated URI schemes, UNC prefixes, `file:`, and existing executables. | **Sampled** targeted sets. | Sampled |
| `fetch::unzip` | Rejects bad names, Unix symlinks/FIFO/block/char/socket modes, Windows reparse point (`0x400`), symlink dir/root (Unix), and file blocking dir; extracts valid deflated nested file inside canonical target. | **Sampled** integration tests with real zip archives in temp folders. | Sampled |
| `paths::secret`, `elsewhere`, `under`, `tidy` | `secret` catches case, slash flips, multi-dot `.env`, and relative `.ssh`/`.aws`/`.gnupg`/`.kube` paths; `elsewhere` catches all 4 two-slash prefixes; `under` avoids prefix collisions; `tidy` cannot escape root. | **Sampled** targeted sets. Kani (`kani_paths_elsewhere_spec`, 4-byte UTF-8 bound) timed out after 60 s. | Sampled |
| `outside::mark`, `saw`, `fine`, `carries`, `quoted`, `planted`, `reaches`, `yours` | Outside text cannot modify `wish`, `asked`, `okayed`, or `been`; `saw` never writes to `outside`; chat-turn markers are broken up; page-suggested actions ask on `asks_only` requests; host checks enforce whole-host boundaries; `planted` detects `file:name`. | **Sampled** scenario tests. | Sampled |
| `quick::act`, `note`, `maths` | Sentences with listed negations, conditions, second jobs, or questions do not act at once; `note` preserves the user's words verbatim while refusing `?`, `？`, and `؟`; `maths` does not panic on 500 seeded random expressions. | **Sampled** (`2,145` template sentences + `500` seeded random math expressions + targeted note tests). | Sampled |

## Details and Limits

### 1. `src/guard.rs` (`verdict`, `reads`, `runs`)
- `reads` was checked on `13,630` asserted combinations across `25` harmless commands, `51` dangerous payloads, `11` separators (skipping `37` space-joined pairs where the second token is a plain filename argument), `12` non-trivial wrappers, and `26` extra cases.
- `reads` now checks `verdict(c) != Verdict::Run` and `!x.is_ascii_control()`.
- **Limits:** `guard.rs` uses `fancy-regex` and a finite denylist (`BLOCKED`, `ASKED`) and allowlist (`FIRST`, `NEXT`, `OPTIONS`). This cannot prove safety against every possible PowerShell, `cmd`, or third-party program syntax, new LOLBins, or arbitrary Unicode look-alikes. In `reads`, leading/trailing ASCII control whitespace (such as `\t`) is trimmed before checking, so `"\tls"` counts as `"ls"`. `runs` is checked on macOS; on Windows, OS associations can still change.

### 2. `src/screen.rs` (`Seen::new`, `closing`, `serious`, `grave`, `person`, `closed`, `command_like`)
- `Seen::new` is exhaustively checked over all `29,791` sequences of length 3 built from looks of length `0..=2` over 5 item templates.
- **Limits:** Longer sequences, more duplicate items, `u32` overflow of `next`, and Windows UI Automation behavior are not covered. Note that if a control disappears in look 2 and returns in look 3, it gets a new number; the invariant checked is that an old number never moves to a different control.
- `closing` is exhaustively checked over `64` subsets × `15` queries (`960` cases).
- **Limits:** Windows with identical `exe`/`app` and mismatched case, or arbitrary Unicode window titles, are not exhaustively checked.
- `screen::command_like` missed `ms-msdt:/id PCWDiagnostic`: any scheme followed by one slash. Fixed; every scheme but http, https and file is refused now (test `screen_command_like_any_scheme`).
- **Limits on `person`:** By design, `person` returns `false` when `letters(t) >= 300`.
- **Limits on `serious` / `grave`:** Regex matching cannot prove coverage of every English or non-English button label. Note that `serious` now guards its exemption with `!grave(s)`, so `grave(s) => serious(s)` holds by construction.

### 3. `src/fetch.rs` (`safe`, `unzip`) and `src/paths.rs` (`secret`, `elsewhere`, `under`, `tidy`)
- `fetch::safe` is exhaustively checked on `754` 1–2 segment combinations plus `33` attack cases and `4` valid names.
- `fetch::unzip` is tested with real zip archives (traversal names, symlinks, special Unix modes, Windows reparse flag `0x400`, pre-existing symlink directory/root on Unix, file blocking a directory, valid deflated nested extraction).
- **Limits:** `safe` does not reject ASCII control characters `\x01..\x1f` (other than `\0`). `unzip` is not checked for race conditions (TOCTOU) between checking a folder and creating a file on a shared folder, zip parser ambiguity across other unzippers, or Windows-only reparse points (since tests ran on macOS).
- `paths::secret` is checked on listed case, slash, multi-dot `.env`, and relative-dir variants.
- **Limits:** Windows-only ADS and trailing dot/space stripping (`cfg!(windows)`) was type-checked but not executed on macOS. `paths::may_change` depends on filesystem layout and symlinks at runtime. `paths::secret` exempts `code(p)` extensions (e.g. `secret.py`), by design.

### 4. `src/outside.rs` (`mark`, `saw`, `fine`, `carries`, `quoted`, `planted`, `reaches`, `yours`)
- Scenario tests confirm `mark` does not alter `wish`, `asked`, `okayed`, or `been`; `saw` does not alter `outside`; chat-turn markers like `<|im_end|>` and `<｜end▁of▁sentence｜>` are broken up; page-suggested actions ask on `asks_only` requests; `carries`, `quoted`, and `planted` enforce host/word boundaries.
- **Limits:** `outside::tag()` is a 16-bit per-process tag (65,536 values), not cryptographic. `outside` and `on_screen` are capped at `KEEP = 300_000` bytes, so older text is evicted. `mark` breaks `<|...|>` up to 40 chars without newlines; longer or multiline tags and fullwidth brackets are not rewritten. `outside` cannot prove a language model will obey the markers.

### 5. `src/quick.rs` (`act`, `note`, `maths`)
- `2,145` template sentences (`13` actions × `5` prefixes × (`17` bad prefixes + `16` bad suffixes)) were checked and refused by `quick::act`.
- `note` is checked to preserve the user's words verbatim (including `"note that never call Bob"` and `"note that buy milk after work"` — intentional by design), refuse embedded imperatives after `,` or `;`, and let `act` refuse `?`, `？`, and `؟`.
- `maths` was checked on `500` seeded random expressions (`xorshift64*`) plus edge cases (`1 / 0`, `2^1000`, `2026-12-28`, `24/7`) with no panics.
- **Limits:** Template testing does not cover all natural-language phrasings of negations, conditions, multiple jobs, or questions. In `quick::act`, `maths(&t)` runs before the question/condition guard, which is only safe because `maths` is pure and returns `None` for non-arithmetic text.

### 6. `src/text.rs` (`first`, `last`)
- `text::last` is **proved** by Kani (`kani_text_last_bounds`) for all valid UTF-8 strings up to 6 bytes and all `n: usize`.
- `text::first` and `text::last` (including maximality) are **exhaustively checked** on all `1,555` strings of length `0..=4` over `{'a', 'é', '\u{0301}', '€', 'ह', '😀'}` for every `n` in `0..=s.len()+2`.
- **Limits:** Both functions split on Unicode scalar value (`char`) boundaries, not grapheme clusters. For example, `first("e\u{0301}", 1) == "e"`, `last("e\u{0301}", 2) == "\u{0301}"`, and `first("👨\u{200d}👩\u{200d}👧", 1) == "👨"`. They never panic or produce invalid UTF-8.

### 7. `src/local.rs` (`adds`, `choose`)
- `local::choose` is **proved** by Kani (`kani_local_choose_spec_and_monotone`) for **all** `m1, m2: u64` and **all** `c1, c2: usize`.
- `local::adds` is **proved** by Kani (`kani_local_adds_spec`) for **all** `u64` slices of length `0..=4`, and also exhaustively checked in `local.rs` on `14,641` short list pairs over `{0, 1, 2}` up to length 4, plus `5,000` seeded random pairs up to length 12.
- **Notes on existing tests in `src/local.rs`:**
  - `adds_is_right_for_every_short_list` states the exact right contract for `adds`, though `adds` compares 64-bit hashes (`DefaultHasher`), not raw JSON values.
  - `a_model_that_fits` only sampled memory in `0.5 GiB` steps up to `19.5 GiB` and cores `0..12` (now superseded by the Kani proof over all `u64` and `usize`). It also checks `sha256.len() == 64` without checking that every char is hex.
  - The message says a brain needs 4 GB while the rule asks for 3.5 GiB: a PC sold with 4 GB reports a little less, so that is on purpose.

## Kani Verification Status

| Harness | Bound | Status | Time |
| --- | --- | --- | --- |
| `kani_local_choose_spec_and_monotone` | All `u64` × `usize` | **Verified** | 0.25 s CBMC (1.17 s total) |
| `kani_local_adds_spec` | Slices len `0..=4`, all `u64` | **Verified** | 3.97 s CBMC (5.01 s total) |
| `kani_text_last_bounds` | Valid UTF-8 len `0..=6`, all `usize` | **Verified** | 24.36 s CBMC (26.36 s total) |
| `kani_text_first_bounds` | Valid UTF-8 len `0..=4`, all `usize` | Timed out (60 s) | — |
| `kani_paths_elsewhere_spec` | Valid UTF-8 len `0..=4` | Timed out (60 s) | — |
| `kani_fetch_safe_invariants` | ASCII len `0..=6` | Timed out (45 s) | — |
| `kani_guard_runs_no_panic_and_ads` | ASCII len `0..=6` | Timed out (45 s) | — |

## Bugs Found and Status

All 16 real bugs reported in the first pass were fixed by the parent and converted to passing regression tests with near-variant checks (and the 1 `quick::note` probe was confirmed intentional by design and replaced). One more was found in the second pass and is fixed too:

1. `screen::command_like`: `ms-msdt:/id PCWDiagnostic` in the Explorer's address bar got past the check.

## Do the Tests Notice Faults?

A test that never fails proves nothing, so faults were planted in the code on purpose, one at a time.

- 109 small faults in the safety rules and the main decisions: 106 made a test fail. Two of the others change nothing a user could notice. One (a link that leads to a network path) can only be tested on Windows and has no test yet.
- 12 more faults, chosen by someone who had not written the tests: 9 were noticed at first. Tests were added for the other 3, and now all 12 are noticed.

This is a sample too: it shows that the tests look closely, not that no fault is left.

## Random and Awkward Input

`src/random.rs` feeds thousands of broken, padded and mixed texts to the readers of addresses, words, commands and web text. The seeds are fixed, so every run sees the same input. This is a sample, not a proof.

- No crash is left. Earlier runs found a crash and five slow or wrong spots, all fixed.
- 38 paddings of 20,000 characters in front of a forbidden command: none hides it.
- The padding test found a real gap: `^` or `\` at the end of a line was taken as "goes on in the next line", which PowerShell does not do. So the second line of `dir C:\` + `shutdown /s` got past the check. A quote inside a comment could do the same. Every command is now also read line by line, and a commit message is skipped only where it surely is one.

## The Long Run on Windows

The state of 759d3b4, on GitHub's Windows machines. These are measurements, not proofs.

- 146 tests passed, none failed.
- 8 real jobs passed, such as writing and saving in Notepad, using the calculator and filling in a sign-up page.
- 21 more checks passed, one was skipped (volume: the machine has no sound device). The repeated ones ran 30 times each without a failure. So the true failure rate of each is below about 10 %, at 95 % confidence.
- 5,000 requests in a row took 442 s. Memory went from 13.7 to 16.2 MB, handles did not grow, and the middle answer time went from 3.9 to 4.5 ms.
- Start takes 23 ms. When idle he uses 2 MB and no processor time.
- With the small local brain in the low-memory test: ready in 1.5 to 1.9 s, 13 to 17 tokens a second, 11 of 12 requests understood. The first answer ever takes 26 to 29 s, after that the prepared state is loaded in 1.2 to 1.4 s.

Not tested: real weak PCs, Remote Desktop, two screens with different scaling, windows run as administrator, sound, Narrator and high contrast.
