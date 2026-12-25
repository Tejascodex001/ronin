"""Runs inside the agent container: counts and times from NOCA's own event log, as JSON."""
import json, sys
from collections import Counter
from datetime import datetime
from pathlib import Path
from noca_agent.executor import needs_approval
from noca_agent.store import Store

store, task = Store(Path("/var/lib/noca")), sys.argv[1]
events, after = [], 0
while page := store.events(task, after=after, limit=1000):
    events += page; after = page[-1]["seq"]
state = store.read_task(task)
audit = [e["data"] for e in events if e["kind"] == "audit"]
at = lambda e: datetime.fromisoformat(e["timestamp"]).timestamp()

model, tools, open_tools, asked, asked_turns = Counter(), Counter(), {}, 0, set()
phase_s, tool_s, sent, tokens, errors = Counter(), 0.0, {}, Counter(), Counter()
for e in audit:
    kind, phase = e["event"], e.get("phase", "?")
    if kind in ("model_request", "model_retry"): model[phase] += 1
    if kind == "model_request": sent[phase, e.get("step_id")] = at(e)
    if kind == "model_response":
        if start := sent.pop((phase, e.get("step_id")), None): phase_s[phase] += at(e) - start
        for k in ("input_tokens", "output_tokens", "cache_read_tokens"): tokens[k] += (e.get("usage") or {}).get(k) or 0
    if kind == "tool_started":
        args = e.get("arguments") or {}
        name = e["tool"] + (":" + str(args["command"]) if e["tool"] in ("terminal", "browser", "local_file") and "command" in args else "")
        tools[name] += 1; open_tools[e["call_id"]] = at(e)
        # NOCA's own rule for what stops and asks without --approve-tools. One stop can hold several calls.
        if needs_approval(e["tool"], args): asked += 1; asked_turns.add((e.get("step_id"), e.get("request_id") or e["call_id"]))
    if kind in ("tool_finished", "tool_error") and e["call_id"] in open_tools: tool_s += at(e) - open_tools.pop(e["call_id"])
    if "error" in kind or kind == "model_retry": errors[f"{kind}:{e.get('error')}"] += 1

print(json.dumps({
    "status": state["status"], "final": state["final"], "requests": state["requests"],
    "last_reason": next((e["data"].get("reason") for e in reversed(events) if e["data"].get("reason")), None),
    "plan": [{"id": s["id"], "profile": s["profile"], "description": s["description"]} for s in (state["plan"] or {}).get("steps", [])],
    "steps": [{"id": s["step_id"], "status": s["status"], "error": s.get("error"), "output": s.get("output")} for s in state["steps"]],
    "model_requests": state["used_requests"], "model_requests_by_phase": model, "tool_calls": sum(tools.values()), "tools": tools,
    "approvals": asked, "approval_stops": len(asked_turns),
    "model_seconds": {k: round(v, 1) for k, v in phase_s.items()}, "tokens_per_second": round(tokens["output_tokens"] / (sum(phase_s.values()) or 1), 1), "tool_seconds": round(tool_s, 1), "tokens": tokens, "errors": errors}))
