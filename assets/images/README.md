# Source of Truth brand assets

## Story

**Say it once.**
The memory layer for tools and teams.

Tell one app how you like things done, and the next one starts from zero. Source of Truth keeps what you've said
in plain files you own, where your apps, agents, and your whole team can all read it. It's built for individual
developers and for teams who share memory, rules, skills, and tasks across every tool they use.

The lobes are the memory, and the needle is the one record every tool points to.

## Colour

| Role | On light | On dark | Contrast on cream / deep |
|------|----------|---------|--------------------------|
| Teal: brand colour, north point | `#0e7490` | `#67e8f9` | 5.0:1 / 11.5:1 |
| Amber: highlight only | `#92400e` | `#f5d078` | 6.6:1 / 11.2:1 |

### Why these colours

- **Teal** sits between blue and green. Blue tends to read as competent and reliable, and green suggests growth.
  This is a design judgement, not a tested effect of teal itself.
- **Amber** is the warm counterpoint, used for memory: saved items, highlights, and the tagline.

### Why the logo uses only one accent

- One focal point: a strong north and a quiet south show direction at a glance.
- Teal and amber are similarly dark (1.3:1), so as two halves they nearly merge in greyscale.
- One accent is easier to theme and holds up at small sizes.
- Amber stays noticeable because it is rare.

Rules: amber never goes in the compass, and the shape must always work in one colour.

## Files

Name pattern: `sot-<form>[-<layout>][-<colour>].svg`

| Part | Values |
|------|--------|
| form | `mark` (compass), `wordmark` (S-compass-T), `lockup` (compass and full name) |
| layout | `horizontal`, `stacked` (lockups only) |
| colour | none = themeable, `-on-light`, `-on-dark`, `-mono` (one colour) |

## Which to use

- Inline SVG in the app: the themeable file. Set `color`, and `--sot-accent` for the north point.
- `<img>` or Markdown: `-on-light` or `-on-dark`, because these cannot inherit page colours.
- Print, engraving, stamps: `-mono`.
- 32px and below: `icon/favicon.svg`, never a lockup or wordmark.

## Spacing and size

- Clear space on every side: at least a quarter of the compass height.
- Minimum heights: compass 24px, wordmark 20px, horizontal lockup 28px, stacked lockup 72px.

## Neutrals

Ink `#1c1917`, cream `#faf7f2`, deep `#17201e`, paper ink `#f7f5f0`.

## Type

| Role | Font |
|------|------|
| Name, logo, headings, interface | Space Grotesk |
| Tagline and large accents, 28px and up | Instrument Serif italic |
| Body text and descriptor | Inter |
| Code | Lilex |

All are under the SIL Open Font License; licences sit beside the files in `assets/fonts/`.
Logo text is already converted to shapes.

## GitHub README header

```html
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/logo/sot-lockup-horizontal-on-dark.svg">
  <img src="assets/images/logo/sot-lockup-horizontal-on-light.svg" alt="Source of Truth" height="64">
</picture>
```
