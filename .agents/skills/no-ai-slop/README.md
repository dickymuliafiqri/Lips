# no-ai-slop

Writer-facing skill for editing prose. Removes 20+ AI writing patterns while keeping the writer's voice, or audits a draft without rewriting it.

Installed from [petergyang/no-ai-slop](https://github.com/petergyang/no-ai-slop) (MIT, Copyright (c) 2026 Peter Yang). Original files: `skills/no-ai-slop/SKILL.md` and `skills/no-ai-slop/eval.md`, copied verbatim except for a `metadata` block in the frontmatter.

| File | Purpose |
|---|---|
| `SKILL.md` | Editing principles, words to cut, patterns to cut, workflow |
| `eval.md` | Post-rewrite checks; run before returning any edited draft |

Modes: **Edit** (default, rewrite + "What changed" list) and **Detect** (quote each slop pattern, short fix, no rewrite).
