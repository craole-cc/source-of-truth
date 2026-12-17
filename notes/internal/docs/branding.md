---
id: fact-branding
type: fact
title: Source of Truth branding
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Source of Truth branding

This file is the single reference for the SOT brand. Assets are in `assets/images/`, fonts in `assets/fonts/`.

## Name

**Source of Truth** on first mention, **SOT** after that.

## Message

> **Say it once.**
> The memory layer for tools and teams.

Tell one app how you like things done, and the next one starts from zero. Source of Truth keeps what you have said
in plain files you own, where your apps, agents and team can read it. It works for one developer or a whole team,
and is growing into a home for shared memory, rules, skills and tasks.

## Voice

- Plain and concrete. Say what it does.
- Calm, with no hype. Memory and working together lead; AI is one use of them.
- Speak to a solo developer and a team alike.
- Describe planned features as planned.

## Logo

A compass needle inside a lobed ring. The lobes are the memory, and the needle is the one record every tool points to.

| Form | File stem | Use |
|------|-----------|-----|
| Mark | `mark` | Favicon, avatar, tight spaces |
| Wordmark (S, compass, T) | `wordmark` | Headers, where people already know SOT |
| Horizontal lockup | `lockup-horizontal` | First impressions, README, landing page |
| Stacked lockup | `lockup-stacked` | Square or centred layouts |
| Loading mark | `mark-loading` | Progress indicator |

Files are named `sot-<form>[-<layout>][-<colour>].svg`, in `assets/images/logo/`.

| Ending | Use |
|--------|-----|
| none | Inline SVG: set `color`, and `--sot-accent` for the north point |
| `-on-light`, `-on-dark` | `<img>` and Markdown, which cannot inherit page colours |
| `-mono` | One colour: print, engraving, stamps |

The loading mark has no colour versions.

### Rules

- Clear space on every side: at least a quarter of the compass height.
- Minimum heights: mark 24px, wordmark 20px, horizontal lockup 28px, stacked lockup 72px.
- At 32px and below, use `icon/favicon.svg`.
- One accent only: teal north, soft south. Amber never goes in the compass.
- Do not stretch, rotate, outline or redraw the logo, or retype its lettering.

## Colour

| Role | On light | On dark | Contrast on cream / deep |
|------|----------|---------|--------------------------|
| Teal: brand colour, north point | `#0e7490` | `#67e8f9` | 5.0:1 / 11.5:1 |
| Amber: highlights only | `#92400e` | `#f5d078` | 6.6:1 / 11.2:1 |

| Neutral | Value |
|---------|-------|
| Ink | `#1c1917` |
| Cream (light background) | `#faf7f2` |
| Deep (dark background) | `#17201e` |
| Paper ink (text on deep) | `#f7f5f0` |

- **Teal** sits between blue and green. Blue tends to read as competent and reliable, and green suggests growth.
  This is a design judgement, not a tested effect of teal itself.
- **Amber** is the warm counterpoint for memory: saved items, highlights and the tagline. It works because it is rare.
- **One accent in the logo** gives a single focal point. Teal and amber are similarly dark (1.3:1), so as two halves
  of the needle they would nearly merge in greyscale.

## Type

| Role | Font |
|------|------|
| Name, headings, interface | Space Grotesk |
| Tagline and large accents, 28px and up | Instrument Serif italic |
| Body text and descriptor | Inter |
| Code | Lilex |

All are under the SIL Open Font License, with licences beside the files.

## Icons and social

| File | Use |
|------|-----|
| `icon/favicon.svg`, `favicon.ico` | Browser tab |
| `icon/apple-touch-icon.png` | iOS home screen |
| `icon/icon-192.png`, `icon-512.png`, `icon-maskable-512.png` | Installable web app |
| `icon/icon-1024.png` | Large app icon |
| `icon/source-of-truth.svg`, `source-of-truth-symbolic.svg` | Linux desktop |
| `social/social-preview.png` | Link previews (1280×640) |
| `social/avatar.png` | Profile picture |

## README header

For the root `README.md`; the paths are relative to the repo root.

```html
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/images/logo/lockup-horizontal-on-dark.svg">
  <img src="assets/images/logo/lockup-horizontal-on-light.svg" alt="Source of Truth" height="64">
</picture>
```
