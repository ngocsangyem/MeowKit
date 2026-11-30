---
section: Migration Notes
---
- A config with a model section is refused as an unknown key by a kit from before this release, which switches off every hook that reads the config on that machine. Upgrade every machine that shares the project before committing one.
