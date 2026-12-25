#!/usr/bin/env python3
"""Codex app-server fixture supplying deterministic, read-only conversation turns."""
import json
import sys


def send(message):
    print(json.dumps(message), flush=True)


if "--print-startup-config" in sys.argv:
    send({"appServerVersion": "99.0.0", "configRequirements": {"requirements": None}})
    sys.exit(0)

features = {
    sys.argv[i + 1]: flag == "--enable"
    for i, flag in enumerate(sys.argv)
    if flag in ("--enable", "--disable")
}
responses = {
    "initialize": {"userAgent": "ardent/99.0.0 fixture"},
    "config/read": {"layers": [], "config": {"features": features, "web_search": "disabled"}},
    "configRequirements/read": {"requirements": None},
    "account/read": {"account": {"type": "chatgpt"}},
    "thread/start": {
        "thread": {"id": "thread"},
        "approvalPolicy": "never",
        "sandbox": {"type": "readOnly", "networkAccess": False},
        "modelProvider": "openai",
        "instructionSources": [],
    },
    "mcpServerStatus/list": {"data": [], "nextCursor": None},
    "turn/start": {"turn": {"id": "turn"}},
}

for line in sys.stdin:
    message = json.loads(line)
    if "id" not in message:
        continue
    method = message["method"]
    send({"id": message["id"], "result": responses[method]})
    if method == "turn/start":
        prompt = json.loads(message["params"]["input"][0]["text"])
        turns = prompt["history"]
        if prompt["request"] == "Why due?":
            assert prompt["selected_node"] == "notes.md#Notes"
            assert prompt["selected_property"] == "issue.due"
            assert turns[-1]["property"] is None
            answer = "Property received"
        elif prompt["request"] == ">create rust.fn --name reset":
            assert prompt["selected_property"] == "issue.due"
            assert all(t["property"] == "issue.due" for t in turns[-2:])
            assert turns[-2]["text"] == "Why due?"
            answer = "Literal received"
        elif prompt["request"] == "Why: here?":
            assert turns[-1]["text"] == "First answer"
            assert turns[-1]["speaker"] == "Agent"
            assert turns[-2]["target"] == prompt["selected_node"]
            answer = "Follow-up received"
        elif turns:
            assert turns[-1]["target"] != prompt["selected_node"]
            answer = "Second target received"
        else:
            answer = "First answer"
        turn = {"threadId": "thread", "turnId": "turn"}
        item = {"type": "agentMessage", "text": json.dumps({"reply": {"answer": answer}})}
        send({"method": "item/completed", "params": {**turn, "item": item}})
        send({"method": "turn/completed", "params": {**turn, "turn": {"id": "turn", "status": "completed"}}})
