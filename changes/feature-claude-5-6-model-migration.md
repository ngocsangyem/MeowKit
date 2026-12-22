---
section: Improvements
---
- The session cost estimate uses current list prices: Opus 5.6 at $4 / $20 per million tokens, Sonnet 5.6 at $2 / $10, Haiku 5.5 at $0.10 / $0.50, and separate prices for Fable and Haiku 4.x. The old figures priced Opus at $15 / $75, so `budget.warn` and `budget.block` notices now come later for the same work; lower those values if you relied on the early notice.
- `mewkit validate --agents` accepts a full Claude model id in an agent file, such as the one `claudeCodeModels` writes. It used to fail every id except `claude-opus-5`.
- Report-writing guidance in the `journal-writer` agent and `mk:investigate` no longer asks for clipped grammar, which newer models follow literally.
- The CLI is built with `serde_json` 1.0.157, which fixes RUSTSEC-2026-0649, RUSTSEC-2026-0650 and RUSTSEC-2026-0659.
