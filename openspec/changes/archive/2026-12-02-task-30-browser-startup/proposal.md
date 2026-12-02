## Why

TASK-30 exposed a delay on the first file open in a session. Closing the terminal during a browser session could also
leave Ardent consuming CPU.

## What Changes

Show the browser while its initial sync runs. Prepare the format plugins used by the project in the background and
report progress in the status bar. End the browser session when its terminal disconnects.

## Capabilities

### Modified Capabilities

- `outline-browser` gains startup progress and terminal disconnect handling.

## Impact

The CLI, terminal browser and format host share this work. Command-line sync keeps its existing lazy plugin loading.
