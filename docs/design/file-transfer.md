# File transfer design notes

> Historical proposal. See the [current architecture](../architecture.md) and [security model](../security.md) for implemented behavior.

Move files between your computers without installing anything else.

## Responsibilities

- Send file / send folder / receive file
- Drag and drop into a session or device page
- Clipboard file transfer where practical
- Transfer progress, pause/cancel
- **Resume interrupted transfers**; large-file support
- Uses the authenticated, encrypted device channel — independent of the video
  stream, so transfers work without an open desktop session

**Status:** design stage (targeted for NodeDesk 0.2).
