---
section: Features
---
- Choose the model an installed agent runs on, per runtime, in the config you already have. One section per runtime (`claudeCodeModels`, `codexModels`, `cursorModels`, `ompModels`, `antigravityModels`) takes a tier or an agent name as a key; `inherit` writes no pin. A project key outranks a user key, an agent key outranks a tier key, and with no key every agent file is written exactly as before. `init` and `upgrade` write the configured model; a key that changes nothing (a misspelled agent, a value the runtime cannot use, any key for Grok or Pi) is reported with the reason. See [Agent Models](/guide/agent-models#choose-a-model).
