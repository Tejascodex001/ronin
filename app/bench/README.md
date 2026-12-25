# Everyday jobs, checked

18 jobs a person would really give an assistant (tidy a folder, add up bills, fix a small program, find what changed in a contract), each with a check that decides pass or fail from the outcome. Made to compare Ronin with other assistants on the same jobs and the same model.

    python3 selftest.py                        # do the checks work? needs no assistant
    python3 run_ronin.py --app <Ronin binary>  # all jobs, one after the other
    python3 run_ronin.py --only sales-total,shop-page --repeat 3

Options: `--parallel n` (default 1, because the server takes 4 requests in all), `--stretch 2` (doubles the time limits on a busy server), `--run name`, `--clean` (removes the work folders). Needs macOS and Python 3.9; the server address is read from `app/brain.local` and never written down.

The work happens in `~/Documents/Ronin Bench/<run>/<id>` (`<run>/<n>/<id>` with `--repeat`). `runs/<run>/` gets the full output, the answer of each job and `results.json`. Ronin runs without a window. When he asks for permission the answer is no, unless you pass `--yes`; none of these jobs needs it. He puts old versions of files he changes into the Trash, as always.

A job ends as **pass**, **fail**, **strayed** (Ronin opened an app or looked at the screen, and was stopped), **timeout** (too slow) or **error** (no answer from the model). Only pass and fail count in the score.

## A job

`tasks/<id>/` holds:

- `task.json`: `{"id", "prompt", "seconds"}`. `{DIR}` in the prompt stands for the work folder, `seconds` is the time limit.
- `files/`: what is in the work folder at the start. Copy it fresh for every run.
- `check.py`: `python3 check.py <work folder> <file with the final answer>` prints `{"pass": true or false, "why": "..."}`. Standard library only, works on any system. It compares with `files/` next to it, so do not let the assistant see or change `tasks/`.

Two checks run a program the assistant wrote (`fix-library`, `hours-script`).

A new job needs at least one right and one wrong result in `selftest.py`. A check may only ask for what the prompt says.
