#!/usr/bin/env python3
"""Negotiate capabilities, then stop reading until the host ends the session."""
import json
import os
from pathlib import Path
import sys
import time

stdin = sys.stdin.buffer
length = int(stdin.readline().partition(b":")[2])
assert stdin.readline() == b"\r\n"
initialize = json.loads(stdin.read(length))
assert initialize["method"] == "initialize"
Path(__file__).with_suffix(".pid").write_text(str(os.getpid()))
response = json.dumps({
    "jsonrpc": "2.0",
    "id": initialize["id"],
    "result": {"capabilities": {"renameProvider": True, "referencesProvider": True}},
}).encode()
sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(response) + response)
sys.stdout.buffer.flush()
time.sleep(60)
