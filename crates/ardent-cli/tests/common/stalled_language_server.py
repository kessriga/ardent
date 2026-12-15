#!/usr/bin/env python3
"""Pause a language server at a chosen protocol step, or release it to serve a rename."""
import json
import os
from pathlib import Path
import sys
import time

stdin = sys.stdin.buffer
program = Path(__file__)
with program.with_suffix(".starts").open("a") as started:
    print(os.getpid(), file=started)


def read():
    header = stdin.readline()
    if not header:
        sys.exit(0)
    length = int(header.partition(b":")[2])
    assert stdin.readline() == b"\r\n"
    return json.loads(stdin.read(length))


def stall():
    program.with_suffix(".pid").write_text(str(os.getpid()))
    time.sleep(60)


def reply(request, result):
    message = json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(message) + message)
    sys.stdout.buffer.flush()


initialize = read()
assert initialize["method"] == "initialize"
stage = program.with_suffix(".stall")
mode = stage.read_text() if stage.exists() else None
if mode == "initialize":
    stall()
elif mode == "preview":
    program.with_suffix(".pid").write_text(str(os.getpid()))
    while not program.with_suffix(".release").exists():
        time.sleep(0.01)

if mode == "movement":
    reply(initialize, {"capabilities": {"definitionProvider": True, "referencesProvider": True,
                                       "textDocumentSync": 1}})
    while True:
        message = read()
        if "id" not in message:
            continue
        assert message["method"] == "textDocument/references"
        params = message["params"]
        start = params["position"]
        from urllib.parse import unquote, urlparse
        source = Path(unquote(urlparse(params["textDocument"]["uri"]).path))
        root = source.parent
        if source.name == "b.probe":
            # Simulate an editor changing the destination during the last projected query.
            if (root / ".ardent/.pending-workspace-edit.yaml").exists():
                tags = root / ".ardent/views/b.probe/@tags.yaml"
                tags.parent.mkdir(parents=True, exist_ok=True)
                tags.write_text("schema: 1\nentries:\n- anchor: {path: 'b.probe', fingerprint: '0000000000000000', status: confirmed}\n  fields: {disabled-actions: ['move-node']}\n")
        end = {**start, "character": start["character"] + 4}
        location = {"uri": params["textDocument"]["uri"], "range": {"start": start, "end": end}}
        reply(message, [location, location] if source.read_text() == "item duplicate" else [location])

reply(initialize, {"capabilities": {"renameProvider": True, "referencesProvider": True}})
if mode == "preview":
    while True:
        request = read()
        if "id" not in request:
            continue
        method = request["method"]
        assert method in ("textDocument/references", "textDocument/rename"), method
        params = request["params"]
        uri = params["textDocument"]["uri"]
        start = params["position"]
        # The selected method is named reset.
        span = {"start": start, "end": {**start, "character": start["character"] + len("reset")}}
        if method == "textDocument/references":
            reply(request, [{"uri": uri, "range": span}])
        else:
            reply(request, {"changes": {uri: [{"range": span, "newText": params["newName"]}]}})
if mode:
    while read()["method"] != mode:
        pass
stall()
