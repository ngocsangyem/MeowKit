---
section: CLI
---
- `mewkit agents model list` shows each installed agent's model, the config level that decided it and whether the file has it; `explain <agent> --target <runtime>` shows every level; `apply` writes pending files and replaces a hand-edited model line only with `--yes`. `mewkit doctor` gains an `agent models` row.
- `mewkit agents model set <agent|tier> --target <runtime> --model <id>` and `reset` edit the config for you (comments kept, backed up first) and then write the agent files; `adopt` records a model line edited by hand as the agent's key.
- `upgrade` now delivers the new kit's prompt to an agent file whose model line you edited by hand, keeping your model, when the previous kit is in the cache; a file changed beyond its model line is still kept whole.
