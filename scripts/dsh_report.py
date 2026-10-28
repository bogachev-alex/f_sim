#!/usr/bin/env python3
"""Print a compact report for a DSH run: final text, handoff status, token usage."""
import glob, json, os, subprocess, sys

run, work, task = sys.argv[1:4]
events = []
for line in open(run):
    try:
        events.append(json.loads(line))
    except ValueError:
        pass
sid = next((e.get("sessionId") for e in events if e.get("type") == "session"), None)
final = next((e.get("text", "") for e in events if e.get("type") == "final"), "")
calls = sum(1 for e in events if e.get("type") == "tool_call")
print(f"tool calls: {calls}")
if final.strip():
    print("final:", final.strip()[:600])
handoff = os.path.join(work, "tasks", task, "handoff.json")
if os.path.exists(handoff):
    h = json.load(open(handoff))
    print(f"handoff: {h['status']} commit={h.get('commit')} files={len(h.get('files', []))}")
    for r in h.get("reqs", []):
        print(f"  {r['id']}: {r['status']}")
    for q in h.get("questions", []):
        print("  question:", q)
else:
    print("handoff: MISSING")
if sid:
    cwd_dir = "--" + work.replace("/", "-").lstrip("-") + "--"
    for f in glob.glob(os.path.expanduser(f"~/.dsh/sessions/*/{sid}/session.v4.jsonl.zstd")):
        out = subprocess.run(["zstd", "-dc", f], capture_output=True, text=True).stdout
        tot = {"inputTokens": 0, "outputTokens": 0, "cacheReadTokens": 0}
        def walk(o):
            if isinstance(o, dict):
                u = o.get("usage")
                if isinstance(u, dict):
                    for k in tot:
                        if isinstance(u.get(k), (int, float)):
                            tot[k] += u[k]
                for v in o.values():
                    walk(v)
            elif isinstance(o, list):
                for v in o:
                    walk(v)
        for l in out.splitlines():
            if '"usage"' in l:
                try:
                    walk(json.loads(l))
                except ValueError:
                    pass
        print("tokens: input {inputTokens} output {outputTokens} cache-read {cacheReadTokens}".format(**tot))
