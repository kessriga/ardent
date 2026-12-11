#!/usr/bin/env python3
"""Negotiate capabilities, then stop reading until the host ends the session."""
import json
import os
from pathlib import Path
import sys
import time

stdin = sys.stdin.buffer
program = Path(__file__)


def read():
    length = int(stdin.readline().partition(b":")[2])
    assert stdin.readline() == b"\r\n"
    return json.loads(stdin.read(length))


def stall():
    program.with_suffix(".pid").write_text(str(os.getpid()))
    time.sleep(60)


initialize = read()
assert initialize["method"] == "initialize"
stage = program.with_suffix(".stall")
if stage.exists() and stage.read_text() == "initialize":
    stall()

response = json.dumps({
    "jsonrpc": "2.0",
    "id": initialize["id"],
    "result": {"capabilities": {"renameProvider": True, "referencesProvider": True}},
}).encode()
sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(response) + response)
sys.stdout.buffer.flush()
if stage.exists():
    while read()["method"] != stage.read_text():
        pass
stall()
