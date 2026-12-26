# anti-ai-slop

UI/UX skill for interface work: checkable rules that separate a designed product from default LLM output.

Source: [nexu-io/open-design `craft/anti-ai-slop.md`](https://github.com/nexu-io/open-design/blob/main/craft/anti-ai-slop.md), itself adapted from [refero_skill](https://github.com/referodesign/refero_skill) (MIT). Content copied verbatim from `SKILL.md` below this metadata block.

| Level | What |
|---|---|
| P0 — cardinal sins | Default Tailwind indigo accents, trust gradients, emoji icons, hardcoded sans display fonts, left-border accent cards, invented metrics, filler copy |
| P1 — soft tells | Generic hero→features→pricing→FAQ→CTA sequence, placeholder image CDNs, >12 raw hex outside `:root`, `var(--accent)` used 6+ times per screen |
| P2 — polish tells | Missing `data-od-id`, decorative blob/wave SVG backgrounds, perfectly symmetric layout |

Use when building or reviewing any UI surface in Lips (Vue views, mobile layouts, the orange-marmalade theme in `src/style.css`).
