# DuraDX Brand Guidelines

DuraDX is an open source durable workflow library for Rust, built by [DuraDX Contributors](https://netadx.ai).
This directory contains official brand assets and guidelines for consistent visual communication.

## Directory Structure

```
brand-assets/
├── README.md                          # This file
├── brand-config.json                  # Machine-readable brand tokens
├── duradx-brand.css                   # CSS custom properties and utility classes
├── logo/
│   ├── duradx-favicon.svg             # 64x64 icon — browser tabs, GitHub avatar
│   ├── duradx-logo-icon.svg           # 100x100 standalone icon — README badges
│   ├── duradx-logo-full.svg           # 480x100 full wordmark — light background
│   └── duradx-logo-dark.svg           # 480x100 full wordmark — dark background
└── colors/
    └── duradx-color-palette.svg       # Visual color palette reference
```

## Logo

The DuraDX logo consists of a **hexagonal shield icon** and the **DuraDX wordmark**.

### Icon Concept

- **Hexagonal shield** — communicates protection, durability, and resilience
- **Stylized "D" arc** (white stroke inside the shield) — the letter D doubles as a workflow arc from start node to end node
- **Two cyan dots** at the arc endpoints — represent workflow checkpoints where steps are persisted to the database

This communicates the core value proposition: workflow steps are checkpointed at every node, protected by a durable execution engine.

### Logo Variants

| File | Size | Background | Use When |
|------|------|------------|----------|
| `duradx-favicon.svg` | 64x64 | Transparent | Browser tabs, bookmarks, crates.io icon |
| `duradx-logo-icon.svg` | 100x100 | Transparent | README badges, space-constrained contexts |
| `duradx-logo-full.svg` | 480x100 | Light (#f8fafc) | Primary use — docs, README, blog posts |
| `duradx-logo-dark.svg` | 480x100 | Dark (#0f172a) | Dark mode README, dark docs themes |

### Clear Space

Maintain clear space around the logo equal to the height of the letter **D** in all four directions.

### Minimum Size

- Digital: 24px height minimum
- Print: 0.25 inches minimum

### Do Not

- Stretch or distort the logo proportions
- Apply drop shadows, outlines, or other effects
- Rotate or flip the logo
- Change colors outside the approved variations
- Place the logo on a background with insufficient contrast
- Use the DuraDX Contributors navy (#132f5e) or green (#7bc03b) as the primary DuraDX color

---

## Color Palette

### Primary Colors

| Token | Hex | RGB | Usage |
|-------|-----|-----|-------|
| Primary Violet | `#7c3aed` | 124, 58, 237 | Main brand color — stability, enterprise, durability |
| Cyan Secondary | `#06b6d4` | 6, 182, 212 | Accent — speed, modern developer experience |
| Rust Accent | `#e85d04` | 232, 93, 4 | Rust language nod — performance, low-level power |
| Dark Background | `#0f172a` | 15, 23, 42 | Code-first dark theme — primary dark background |

### Violet Scale

| Token | Hex | Usage |
|-------|-----|-------|
| Violet Light | `#8b5cf6` | Hover states, lighter emphasis |
| Violet Primary | `#7c3aed` | Primary brand color |
| Violet Dark | `#5b21b6` | Pressed/active states, deep emphasis |

### Cyan Scale

| Token | Hex | Usage |
|-------|-----|-------|
| Cyan Light | `#22d3ee` | Lighter accents, highlights |
| Cyan Primary | `#06b6d4` | Secondary brand color |
| Cyan Dark | `#0891b2` | Darker accents, pressed states |

### Supporting Colors

| Token | Hex | Usage |
|-------|-----|-------|
| Surface | `#1e293b` | Card and panel backgrounds in dark mode |
| Border | `#334155` | Borders in dark mode |
| Text Primary | `#f1f5f9` | Primary text on dark backgrounds |
| Text Secondary | `#94a3b8` | Muted/secondary text |
| Text Dark | `#1e293b` | Text on light backgrounds |
| Light Background | `#f8fafc` | Light mode background |

### Semantic Colors

| Token | Hex | Usage |
|-------|-----|-------|
| Success | `#10b981` | Workflow completed, step succeeded |
| Warning | `#f59e0b` | Workflow retrying, degraded state |
| Danger | `#ef4444` | Workflow failed, step error |
| Info | `#3b82f6` | Informational messages |

### Gradients

| Name | Colors | Direction | Usage |
|------|--------|-----------|-------|
| Brand Primary | `#7c3aed` to `#06b6d4` | 135deg | Hero areas, CTAs, primary emphasis |
| Dark Surface | `#0f172a` to `#1e293b` | 135deg | Card backgrounds, dark section fills |
| Rust Accent | `#e85d04` to `#f59e0b` | 90deg | Performance callouts, Rust ecosystem highlights |
| Success Flow | `#10b981` to `#06b6d4` | 90deg | Completed workflow indicators |

---

## Typography

| Role | Font Family | Weights | Usage |
|------|------------|---------|-------|
| Headings | Inter, Arial, sans-serif | 700, 600 | Page titles, section headings |
| Body | Inter, Arial, sans-serif | 400, 300 | Content, descriptions |
| Code | JetBrains Mono, Courier New, monospace | 400 | Code blocks, API signatures, CLI output |

### Type Scale

| Token | Size | Usage |
|-------|------|-------|
| `--duradx-text-xs` | 12px | Labels, captions, micro text |
| `--duradx-text-sm` | 14px | Body text, buttons |
| `--duradx-text-base` | 16px | Large body, introductory text |
| `--duradx-text-2xl` | 24px | Section headings (H3) |
| `--duradx-text-4xl` | 36px | Page headings (H2) |
| `--duradx-text-5xl` | 48px | Hero headings (H1) |

---

## CSS Usage

Import `duradx-brand.css` to access all brand tokens and utility classes:

```html
<link rel="stylesheet" href="duradx-brand.css" />
```

### CSS Custom Properties

```css
/* Colors */
var(--duradx-primary)       /* #7c3aed */
var(--duradx-secondary)     /* #06b6d4 */
var(--duradx-rust)          /* #e85d04 */
var(--duradx-dark)          /* #0f172a */

/* Gradients */
var(--duradx-gradient-brand)    /* violet to cyan */
var(--duradx-gradient-rust)     /* orange to amber */

/* Typography */
var(--duradx-font-headings)     /* Inter, Arial, sans-serif */
var(--duradx-font-code)         /* JetBrains Mono, Courier New, monospace */
```

### Utility Classes

```html
<!-- Buttons -->
<button class="duradx-btn duradx-btn-primary">Get Started</button>
<button class="duradx-btn duradx-btn-gradient">Deploy Now</button>

<!-- Cards -->
<div class="duradx-card">...</div>
<div class="duradx-card-accent">...</div>

<!-- Badges -->
<span class="duradx-badge duradx-badge-primary">workflow</span>
<span class="duradx-badge duradx-badge-rust">rust</span>

<!-- Gradient text -->
<h1 class="duradx-h1 duradx-text-gradient">DuraDX</h1>

<!-- Code block -->
<pre class="duradx-code-block">cargo add duradx</pre>
<code class="duradx-code-inline">WorkflowContext</code>
```

---

## Relationship to DuraDX Contributors Brand

DuraDX is a DuraDX Contributors open source project. The brands are related but distinct:

| Aspect | DuraDX Contributors | DuraDX |
|--------|-----------|--------|
| Primary color | Navy `#132f5e` | Violet `#7c3aed` |
| Secondary color | Green `#7bc03b` | Cyan `#06b6d4` |
| Accent | — | Rust orange `#e85d04` |
| Dark background | `#1e293b` | `#0f172a` |
| Font (headings) | Inter | Inter |
| Font (code) | JetBrains Mono | JetBrains Mono |
| Tagline | Building Smarter MVPs with AI | Durable Workflows for Rust |

DuraDX should always be recognizable as a DuraDX Contributors product while having its own distinct developer-focused identity.

---

## SVG Standards

All SVG files in this directory follow these standards:

1. Begin with `<?xml version="1.0" encoding="UTF-8"?>`
2. Include a metadata comment block with name, version, date, colors, and usage
3. Use `xmlns="http://www.w3.org/2000/svg"` namespace
4. Use only official DuraDX hex color values
5. Use `font-family="Inter, Arial, sans-serif"` for text (no external font embeds)
6. Use `&amp;` instead of `&` in text content
7. Include both `viewBox` and explicit `width`/`height` attributes
8. Have no broken or unclosed XML tags

---

## machine-Readable Tokens

All brand tokens are available in `brand-config.json` for programmatic use in design tools,
build pipelines, and documentation generators.

```bash
# Validate the JSON
jq . brand-assets/brand-config.json
```

---

## Contact

For questions about DuraDX brand usage or to request custom assets:

- Design: design@netadx.ai
- Project: https://github.com/duradx-oss/duradx
- Company: https://netadx.ai

---

Built by [DuraDX Contributors Technology Company Limited](https://netadx.ai) · MIT License