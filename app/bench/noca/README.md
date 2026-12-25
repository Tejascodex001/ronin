# NOCA on the bench jobs

Runs [NVIDIA NOCA](https://github.com/NVIDIA/NOCA) (commit 0807956) on the jobs in `app/bench/tasks`, with our DeepSeek server, so it can be compared with Ronin.
NOCA only ever runs in containers. Nothing of it is installed on the Mac and the Mac is never its target.

    git clone https://github.com/NVIDIA/NOCA /some/folder
    python3 run_noca.py --build --src /some/folder      # once, and after changing agent.toml or stats.py
    python3 run_noca.py                                 # all jobs, writes results.json
    python3 run_noca.py sales-total --effort low        # one job, with Ronin's thinking level

The model's address and name come from `NOCA_BENCH_MODEL` (address, a space, name) or the two lines of `app/brain.local`. They are passed by environment and are not written into the image or the results.

## What runs

For every job, new and removed afterwards:

- **target**: a small Linux computer with NOCA's own terminal and browser controllers. Tools as on this Mac: python3 without pandas, node, git, jq, ripgrep, sqlite3. The job folder is mounted at `/work`, and nothing else of the Mac is.
- **agent**: NOCA's own agent, which talks to the target over HTTPS with a throwaway certificate and token.
- a private network with no published ports. All containers together stay under 2.8 GB, also with `--parallel 3`. A job uses about 250 MB.

`check.py` also runs in a container without network, because it may run code that NOCA wrote.

## Settings

`agent.toml` has NOCA's recommended settings for DeepSeek V4.1 Flash 1214, written out because a server may call the model by another name and NOCA only knows the exact one.
Jobs run with `--mode sequential --approve-tools`. NOCA ships no skills of its own, so there are none to load.
One setting is only there for our server: `force_tool_calls = false`. The server refuses a forced tool call when the schema uses `$defs`, and NOCA's plan does.

## results.json

| Field | Meaning |
|---|---|
| `outcome`, `pass` | as in `run_ronin.py`: pass, fail, timeout (not finished within limit times `--stretch`) or error (the model server failed). Only pass and fail count |
| `in_time` | done within the plain limit, without `--stretch` |
| `seconds` | from start to final answer, without starting the containers |
| `model_requests`, `tool_calls` | from NOCA's own log |
| `approvals`, `approval_stops` | tool calls that would have needed a yes without `--approve-tools`, by NOCA's own rule, and how many times it would have stopped to ask (one stop can hold several calls) |
| `pass_on_conclusion_alone` | the verdict on the closing summary only. `pass` also counts the step reports, as `noca task result` shows both |
| `nudges` | times NOCA stopped for a person anyway and got a fixed "use your best judgement" answer (at most 3) |
| `tokens_per_second` | how fast the model server was during the job. It is shared, so compare tokens and requests as well as seconds |

`runs/<job>/` keeps the work folder, the answer, `details.json` and NOCA's full log (`state/tasks.sqlite3`).

## Not the same as a normal NOCA

- No desktop controller: it needs a real screen. A step that asks for one fails.
- No file transfer between agent and target: that goes through NOCA's host program over SSH. NOCA has to write files with its terminal tools.
- No admin rights in the target. `pip install` and `npm install` into its own home work.

## State on 25 December 2026

Stopped early to save mobile data. `results/2026-12-25-first-run.json` has 15 of 18 jobs, run on an overloaded server with `--stretch 4`. `results/2026-12-25-forced-invalid.json` is a failed setting, do not compare with it.
The images on this Mac still hold that failed setting: run `--build` before the next job.
