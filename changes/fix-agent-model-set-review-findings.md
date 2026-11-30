---
section: Bug Fixes
---
- `mewkit agents model set|reset|adopt` reads and edits the config under the lock, so a concurrent write is no longer lost; a `--scope user` write also takes a lock beside `~/.meowkit/config.yaml`, which serializes parallel worktrees.
- The project config keeps its file mode when rewritten, a new `~/.meowkit/` is created 0700, and a symlinked user config (a dotfile manager's link) is written through to its target instead of being replaced by a regular file.
- `upgrade` carrying a hand-edited model line into the new kit's agent file uses that file's line ending, so a CRLF file no longer leaves mixed endings.
