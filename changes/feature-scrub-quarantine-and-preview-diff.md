---
section: Bug Fixes
---
- `mk:preview`'s PR-diff scrub step now writes the scrubbed diff. It piped the diff into `secret-scrub.cjs`, a module that reads no stdin, so the patch was empty; the step now calls the module's `scrubSecrets`, writes to `.meowkit/tmp/`, and stops when the patch is empty. Its text no longer claims the scrubber masks internal hostnames, which it does not.
- `mk:web-to-markdown` now secret-scrubs the quarantine copy of an injection-stopped page, like every other write; the injection text is kept for review.
