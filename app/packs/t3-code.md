name: T3 Code
here: file ~/.t3/userdata/settings.json
tools: code_task

# code_task
Hand a coding job to an agent in the T3 Code app (Claude, ChatGPT, Antigravity, whatever is set up there): work on one of the user's projects there, or anything big. Not for a script, a small new thing or a file the user names: do those yourself. The user picks the project and thread on screen. Returns once it is sent, not when the work is done.

# always
Work on one of the user's projects in T3 Code, and anything big, goes to code_task, unless the user tells you to do it yourself; the app itself asks which project and thread, so never ask that.
