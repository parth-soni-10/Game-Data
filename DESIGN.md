# Game Hours design system

Game Hours uses **Microsoft Fluent 2** as its official design-system model. This
document records how that model maps to the real stylesheets and templates in
the repository. It is descriptive first: the values below are the values in
`web/css/site.css` and `web/css/recap.css`. Fluent 2 supplies the token layers
and rules; it does not replace the existing Game Hours palette, typefaces or
radii.

The site and the dashboard/leaderboard are two surfaces of the same product:

- **Public site** (`web/css/site.css`): `/`, `/about`, `/contact`, `/privacy`,
  `/changelog`, `/login`, `/404`, and the shared header, footer and suggest
  dialog. Warm paper and olive neutrals with one lime accent. Light and dark
  follow the system setting only.
- **Recap app** (`web/css/recap.css`): `/dashboard` and `/leaderboard`. The
  stylesheet is scoped to `.recap-page` and adds a calm near-white app shell in
  light and a green-tinted dark shell with an amber accent in dark. These
  pages also load `site.css`, so their site-level overrides live in
  `recap.css`.

Relevant pages are `web/index.html`, `web/about.html`, `web/contact.html`,
`web/privacy.html`, `web/changelog.html`, `web/leaderboard.html`,
`web/login.html`, `web/dashboard.html`, `web/demo.html`, `web/wrapped.html` and
`web/404.html`.
The 2026 wrapped film on the home page and on `/wrapped` is drawn on a canvas
that keeps its fixed cream paper look in both themes; the page around it uses
the site tokens. Theme scripts are
`web/js/dashboard.js` and
`web/js/leaderboard.js`. Screenshot evidence lives in `ui-check-shots/`.

## Fluent 2 sources used

Accessed 2026-12-26. Fluent 2 uses global tokens for raw values and alias
tokens for semantic roles, then maps those roles to light and dark themes.

- Design tokens: <https://fluent2.microsoft.design/design-tokens>
- Color: <https://fluent2.microsoft.design/color>
- Web alias color tokens: <https://fluent2.microsoft.design/color-tokens> and
  <https://fluent2.microsoft.design/color-tokens2>
- Typography: <https://fluent2.microsoft.design/typography>
- Layout and spacing: <https://fluent2.microsoft.design/layout>
- Shapes and corner radius: <https://fluent2.microsoft.design/shapes>
- Elevation: <https://fluent2.microsoft.design/elevation>
- Motion: <https://fluent2.microsoft.design/motion>
- Accessibility, focus and contrast: <https://fluent2.microsoft.design/accessibility>

### Fluent 2 model applied here

- **Two layers.** In `site.css`, the raw `:root` values (`--paper`, `--ink`,
  `--accent`, and so on) are the global layer. `--surface-page`,
  `--surface-card`, `--surface-field` and `--focus-ring` are alias tokens
  that point at those raw values. `recap.css` combines both layers in one
  scoped token block because the values belong to `.recap-page` only.
- **Semantic roles, not borrowed colors.** Fluent 2 role names such as neutral
  surfaces, text, stroke, brand, status and focus guided the tables below. The
  actual hex/rgba values remain Game Hours values because replacing them with
  Fluent palette values would visibly change the approved site.
- **Theme mapping is explicit.** Each role has a light and dark value where
  the two themes differ. Shared values (the lime accent, overlay scrims and
  poster scrims) are declared once. No new dark override is added for a token
  whose value does not change.
- **Accessibility is part of the system.** Text contrast of at least 4.5:1 is
  enforced by `tests/contrast.test.mjs`; focus visibility, reduced motion and
  target sizes are CSS rules described below.

## Color roles

### Public site palette

Declared in `:root` in `web/css/site.css`; dark values are in the
`@media (prefers-color-scheme: dark)` `:root` block.

| Role | Token | Light | Dark | Why it stays |
| --- | --- | --- | --- | --- |
| Page surface | `--paper` | `#f4f1e8` | `#12150e` | Warm paper is the public-site canvas; it is also the text color on ink surfaces (`--band-ink`, toast, skip link). |
| Fixed film paper | `--wrapped-film-paper` | `#f4f1e8` | `#f4f1e8` | The 2026 wrapped film keeps its cream paper look in both themes. It is declared once in `:root` and used for the film stage. |
| Card, field surface | `--panel` | `#eae7da` | `#191d13` | Existing quiet panel tone for cards, menu panels and fields. |
| Primary text | `--ink` | `#1c2215` | `#f0efe4` | Olive-black in light, warm off-white in dark; also the focus-ring source and the inverted toast background. |
| Muted text | `--muted` | `#535b46` | `#a9af98` | Secondary copy, breadcrumb separators, labels and footer links. |
| Heading and strong accent text | `--accent` | `#c6ee4a` | `#b9df64` | The lime from the app icon; softened in dark so it does not glare, still 4.5:1 on dark surfaces. |
| Text on accent | `--accent-ink` | `#161a0f` | `#14180c` | Dark ink on lime for primary buttons and selection. |
| Hairline stroke | `--line` | `#d8d4c3` | `#2b3122` | Card borders, dividers and decorative rules. |
| Strong stroke | `--line-strong` | `#b5b29e` | `#5a6150` | Hover borders, button outlines, accordion rules and underlines. |
| Control stroke | `--line-control` | `#7e846f` | `#6e7563` | Form field and quiet-button borders. |
| Dark band surface | `--band-bg` | `#1c2215` | `#1b2014` | The landing-page dark band; uses light band ink in both themes. |
| Dark band text | `--band-ink` | `#f4f1e8` | `#f0efe4` | Text on the dark band and its inverted focus ring. |
| Error text | `--error` | `#962913` | `#e6a394` | Error copy and invalid-field messaging; softened in dark and checked against all site surfaces. |

Alias tokens in the same `:root` block:

| Alias | Value | Used by |
| --- | --- | --- |
| `--surface-page` | `var(--paper)` | `body` background and page-level surfaces. |
| `--surface-card` | `var(--panel)` | Shared card/panel role; existing rules may still use `--panel` directly. |
| `--surface-field` | `var(--panel)` | Shared field surface role; form rules also reference `--panel`/`--paper`. |
| `--surface-raised` | `#eae7da` light / `#222a1f` dark | Popups and dialog panels (`.suggest-dialog__panel`); lighter than the card surface in dark. |
| `--surface-float` | `#1c2215` light / `#222a1f` dark | Floating toast and tooltip backgrounds (`.suggest-toast`, `.gh-tooltip`); lighter than the page in dark. |
| `--float-ink` | `#f4f1e8` light / `#f0efe4` dark | Text, check mark and label color on `--surface-float`; near-white, not `#fff`. |
| `--edge-top` | `#d8d4c3` light / `#5e6d55` dark | Thin lit top edge on cards, dialogs, toasts and tooltips in dark. |
| `--focus-ring` | `var(--ink)` | Alias for the default focus color; the global focus rule currently uses `--ink` directly and the band overrides it to `--band-ink`. |

Derived surface and state colors use `color-mix()` with these tokens rather
than new literals:

- `.site-stats__item` is a flat stat with a `--line-strong` top rule and no
  fill, shadow or icon. The two public counts stay plain text.
- `.site-stats__head` only aligns the label; the old icon tile was removed in
  the AI-pattern strip pass.
- `.btn--primary` uses `--accent` background, `--accent-ink` text and border.
  Its local component variables `--btn-hover-bg: var(--ink)` and
  `--btn-hover-ink: var(--paper)` drive the hover/focus fill. `.btn--quiet`
  hovers to `--ink`/`--paper`.
- `.band .btn` overrides the same component variables to
  `--btn-hover-bg: var(--band-ink)` and `--btn-hover-ink: var(--band-bg)` so
  the button inverts correctly on the dark band.

**Fluent 2 comparison.** Fluent's neutral and brand palettes are not copied
in. The warm paper/olive pair and lime accent are Game Hours' established
colors; swapping them for Fluent brand blue or Fluent neutral greys would be a
redesign. Fluent's semantic role structure is followed instead, and the
existing values are checked for contrast.

### Recap dashboard and leaderboard palette

Declared on `.recap-page` in `web/css/recap.css`; dark values are repeated in
`:root[data-theme="dark"] body.recap-page` and in the system-dark block
`:root:not([data-theme]) body.recap-page` under
`@media (prefers-color-scheme: dark)`.

| Role | Token | Light | Dark |
| --- | --- | --- | --- |
| Outer canvas | `--recap-canvas` | `#f1f1f5` | `#09100d` |
| App frame | `--recap-frame` | `#fbfbfd` | `#09100d` |
| Sidebar | `--recap-side` | `#f5f5f8` | `#09100d` |
| App background | `--recap-bg` | `#fafafd` | `#09100d` |
| Panel surface | `--recap-panel` | `#ffffff` | `#141d18` |
| Secondary panel | `--recap-panel-2` | `#f6f6fa` | `#19241e` |
| Soft inset surface | `--recap-soft` | `#f1f1f6` | `#1b2821` |
| Field surface | `--recap-field` | `#ffffff` | `#0a120e` |
| Overlay surface | `--recap-overlay` | `#ffffff` | `#1e2b24` |
| Lit top edge | `--recap-edge-top` | `#e8e9f0` | `#466052` |
| Hover surface | `--recap-hover` | `#eef0f6` | `#203029` |
| Primary text | `--recap-text` | `#1b1d24` | `#e2eae3` |
| Muted text | `--recap-muted` | `#626878` | `#9aaba2` |
| Faint metadata text | `--recap-faint` | `#666c7c` | `#b6c5bd` |
| Inverted ink surface | `--recap-ink` | `#1c1e26` | `#e2eae3` |
| Text on inverted ink | `--recap-on-ink` | `#fbfbfd` | `#09100d` |
| Accent | `--recap-accent` | `#4053d6` | `#e9b25d` |
| Accent soft background | `--recap-accent-soft` | `#eef0ff` | `rgba(233, 178, 93, 0.13)` |
| Text on accent | `--recap-on-accent` | `#ffffff` | `#1b1305` |
| Success | `--recap-good` | `#2e7a59` | `#a8c99a` |
| Error / bad | `--recap-bad` | `#b14034` | `#e5a095` |
| Text on bad | `--recap-on-bad` | `#ffffff` | `#1f0a06` |
| Warning | `--recap-warn` | `#6b4812` | `#edc07f` |
| Hairline stroke | `--recap-line` | `#e8e9f0` | `#26362e` |
| Strong stroke | `--recap-line-strong` | `#d7d9e4` | `#3c5245` |
| Canvas dot grid | `--recap-dots` | `rgba(34, 38, 64, 0.09)` | `rgba(255, 255, 255, 0.055)` |
| Chart grid line | `--recap-grid-line` | `rgba(34, 38, 64, 0.055)` | `rgba(255, 255, 255, 0.055)` |
| Hero/card RGB channels | `--recap-card-rgb` | `255, 255, 255` | `20, 29, 24` |
| Glow A | `--recap-glow-a` | `rgba(139, 148, 244, 0.22)` | `rgba(233, 178, 93, 0.1)` |
| Glow B | `--recap-glow-b` | `rgba(244, 178, 138, 0.22)` | `rgba(233, 178, 93, 0.08)` |

Gradient and pattern tokens in the same block:

| Token | Light | Dark | Use |
| --- | --- | --- | --- |
| `--recap-hero-bg` | Warm/cool radials over `#f9f8fd`, `#f5f1f8`, `#f3f0f7` | Amber radial over `#141d18`, `#19241e`, `#09100d` | Hero panel background. |
| `--recap-chart-bg` | Warm/cool radials over `#f7f7fd`, `#faf6f9`, `#f4f4fb` | Amber radial over `#141d18`, `#09100d` | Chart panel background. |
| `--recap-sidecard-bg` | `#f3f2fc`, `#f7f2f5`, `#fbf4ef` | `#19241e`, `#141d18`, `#09100d` | Sidebar/side card gradient. |
| `--recap-hatch-opacity` | `0` | `1` | Hides or shows the hero hatch. |
| `--recap-hatch-line` | `rgba(233, 178, 93, 0.16)` | same (shared) | Line color in the `.recap-hero__hatch` repeating gradient. |

Recap overlays and poster/elevation values shared by both themes, declared
once on `.recap-page`:

| Token | Value | Use |
| --- | --- | --- |
| `--recap-poster-scrim` | `rgba(14, 15, 13, 0.78)` | `.poster-tile__time` background behind the play-time chip. |
| `--recap-poster-scrim-ink` | `#f4f3ec` | `.poster-tile__time` text. |
| `--recap-dialog-scrim` | `rgba(10, 11, 9, 0.5)` | `.recap-dialog__backdrop` background. |
| `--recap-shadow-stats` | `0 12px 26px -20px rgba(0, 0, 0, 0.5)` | Reserved alias; `.leaderboard-public .site-stats__item` is flat after the strip pass. |

**Fluent 2 comparison.** The recap surface uses a blue accent in light and an
amber accent in dark over green-tinted dark surfaces. This is the existing approved
dashboard look; it is not replaced with Fluent Web alias colors. The token
split still follows Fluent's neutral/surface/text/stroke/brand/status roles.
The leaderboard reuses public site stat markup and overrides it in
`web/css/recap.css` with `--recap-panel`, `--recap-text`, `--recap-muted`,
`--recap-line` and `--recap-shadow-stats`.

### Status colors

- **Public site:** `--error` is the only status text token (`#962913` light,
  `#e6a394` dark) and must pass 4.5:1 on `--paper`, `--panel` and the mixed
  stats-card top surface.
- **Recap:** `--recap-good` (success), `--recap-bad` (error) and `--recap-warn`
  (warning). Status chips usually tint a surface with `color-mix()` from the
  status token and `--recap-panel` (for example 10% for good/bad chips) and
  keep status text in the status token. `--recap-on-bad` is the text color on
  solid bad fills. `--recap-accent` is also the warning color in dark.
- Status is always paired with text or a label; color is not the only signal.
  Status token values are fixed by the contrast tests rather than by Fluent's
  semantic red/green defaults.

## Typography

Fluent 2 defines a type ramp by role (caption, body, subtitle, title, display).
Game Hours keeps its own two families and sizes so existing layouts do not
shift.

Fonts in `web/css/site.css` (files under `web/assets/fonts/`):

- `--sans`: `'Space Grotesk', ui-sans-serif, system-ui, -apple-system, 'Segoe UI', sans-serif`.
  Variable font weight 400–700 from `web/assets/fonts/space-grotesk.woff2`.
- `--mono`: `'IBM Plex Mono', ui-monospace, 'SFMono-Regular', Menlo, Consolas, monospace`.
  Weights 400 and 500 from `web/assets/fonts/plex-mono-400.woff2` and
  `web/assets/fonts/plex-mono-500.woff2`.
- Body text uses `--sans`, `--text-body`, weight 400, line-height 1.5.

Public site ramp tokens (in `:root`):

| Token | Value | Role |
| --- | --- | --- |
| `--text-2xs` | `0.75rem` (12px) | Small mono metadata, dates, eyebrow-style labels. |
| `--text-xs` | `0.8125rem` (13px) | Compact text where the token is used. |
| `--text-sm` | `0.875rem` (14px) | Small supporting text, toast copy, labels. |
| `--text-base` | `0.9375rem` (15px) | Form hints and compact interface copy. |
| `--text-md` | `1rem` (16px) | Field labels and medium UI text. |
| `--text-body` | `1.0625rem` (17px) | Default body size. |
| `--text-lg` | `1.25rem` (20px) | Larger UI text where the token is used. |
| `--text-xl` | `clamp(1.375rem, 1.1rem + 1vw, 1.75rem)` (22–28px) | Prose section headings (`.prose h2`). |

Display and heading recipes are intentionally still responsive `clamp()`
expressions rather than ramp tokens, because they were tuned for the existing
layout:

- `.hero__title`: `clamp(3.2rem, 0.9rem + 11vw, 9rem)`, weight 500,
  line-height 0.92, letter-spacing -0.045em.
- `.prose h1`: `clamp(2.5rem, 1.3rem + 5vw, 4.5rem)`, weight 500,
  line-height 0.98.
- `.facts .fact__num`: `clamp(3rem, 1.6rem + 6vw, 6rem)`, tabular numerals.
- `.band h2`: `clamp(2.25rem, 1rem + 5vw, 5rem)`, weight 500, line-height 0.98.
- `.site-stats strong`: `clamp(1.75rem, 1.35rem + 1.4vw, 2.35rem)`, weight
  600, tabular numerals.
- `.hero__lede`: `clamp(1.0625rem, 0.95rem + 0.4vw, 1.25rem)`, line-height 1.5.
- Mono metadata commonly uses `--mono` at 0.75–0.8125rem with positive
  letter-spacing (0.02em–0.04em).

Recap ramp tokens (on `.recap-page`; base font is `1rem`/1.5):

| Token | Value | Role |
| --- | --- | --- |
| `--recap-text-2xs` | `0.76rem` (12.16px) | Notes and small metadata (`.recap-note`). |
| `--recap-text-xs` | `0.8rem` (12.8px) | Compact UI labels where used. |
| `--recap-text-sm` | `0.84rem` (13.44px) | Small supporting copy where used. |
| `--recap-text-base` | `0.95rem` (15.2px) | Default compact recap text where used. |
| `--recap-text-lg` | `1.05rem` (16.8px) | Panel/section headings (`.recap-panel h2`, `.recap-section h2`) and matching title copy. |

Recap display recipes stay as real CSS expressions: `.recap-hero__total` is
`clamp(3.1rem, 7.5vw, 4.9rem)` weight 600 with tabular numerals, and the
sidebar total uses `1.65rem` weight 600. Many dashboard component sizes are
still literal rem values for layout reasons; new work should prefer the ramp
where a token fits.

**Fluent 2 comparison.** Fluent's default Segoe UI stack is a fallback only in
`--sans`; Game Hours keeps Space Grotesk and IBM Plex Mono as the brand
typefaces. The local ramp values differ from Fluent's global type steps and
remain unchanged to avoid visual drift.

## Spacing, layout and radius

### Spacing

The site and recap use a 4px base step, consistent with Fluent 2's 4px global
spacing ramp.

| Token | Value | Token | Value |
| --- | --- | --- | --- |
| `--space-1` | `0.25rem` (4px) | `--recap-space-1` | `0.25rem` (4px) |
| `--space-2` | `0.5rem` (8px) | `--recap-space-2` | `0.5rem` (8px) |
| `--space-3` | `0.75rem` (12px) | `--recap-space-3` | `0.75rem` (12px) |
| `--space-4` | `1rem` (16px) | `--recap-space-4` | `1rem` (16px) |
| `--space-5` | `1.5rem` (24px) | `--recap-space-5` | `1.5rem` (24px) |
| `--space-6` | `2rem` (32px) | `--recap-space-6` | `2rem` (32px) |
| `--space-7` | `2.5rem` (40px) |  |  |
| `--space-8` | `3rem` (48px) |  |  |

Layout tokens and containers:

- Site: `--max` is `75rem` and `--pad` is `clamp(1rem, 4vw, 2.5rem)`. `.wrap` uses
  `width: min(100% - 2 * var(--pad), var(--max))`. `.prose` is capped at
  `44rem`. The suggest widget uses the same fluid gutter with a `72rem` cap.
- Recap: `--recap-frame` is `width: min(100%, 92rem)` with a 264px sidebar at
  desktop; `--recap-pad-card` is `1.6rem` and `--recap-gap` is `1.25rem` for
  card rhythm. `.leaderboard-public__wrap` uses
  `min(100% - 2 * clamp(1rem, 4vw, 2.5rem), 72rem)`.
- Breakpoints in use are `22rem`, `30rem`, `40rem`, `48rem`, `56rem`,
  `63.9rem`, `64rem`, `72rem` and `86rem` (plus combined ranges in
  `recap.css`). Existing rules use these literal media queries; no new
  breakpoint token is invented here.
- Spacing is only partially tokenized today. The audit moved matching values
  in `.site-stats` (`gap: var(--space-3)`, `margin-top: var(--space-5)`),
  `.site-stats__head` (`gap: var(--space-2)`) and `.site-footer__row`
  (`gap: var(--space-4)`, desktop `gap: var(--space-6)`). Other raw spacing
  stays as-is because there is no matching token or changing it would alter
  the layout; use the existing token scale for new work.

### Radius

Fluent 2 shapes use a corner-radius scale, with circular/pill controls for
fully rounded elements. Game Hours keeps larger card radii and pill controls
than Fluent's default UI corner tokens; the values are recorded, not replaced.

| Token | Value | Use |
| --- | --- | --- |
| `--radius` | `10px` | Shared site control radius (buttons, toast, text fields, panel controls; 11 uses). |
| `--radius-card` | `18px` | Demo frame wrapper card radius. |
| `--radius-pill` | `999px` | Pill control and badge radius. |
| `--recap-radius-frame` | `32px` | Outer `.recap-frame` app shell. |
| `--recap-radius-card` | `26px` | `.recap-panel` and matching recap cards. |
| `--recap-radius-inner` | `18px` | Inner recap surfaces where used. |

Existing raw radius values stay for visual parity: site `999px` pills,
`16px` suggest panel, `8px`
tooltip, `6px` FAQ focus ring, `3px` focus outline radius, `50%` loading
spinner and `4px 4px 0 0`; recap `999px` pills, `24px`, `20px`, `16px`, `14px`,
`12px`, `10px`, `9px`, `8px`, `4px`, `3px`, `2px`, `0` and small rem radii.
Do not convert these blindly, because changing a radius changes the rendered
look. New shared radii should become tokens with a visual check.

## Elevation and depth

Fluent 2 separates elevation into subtle resting, raised and overlay layers.
The site and recap use different elevation recipes and keep them as tokens.

### Public site

Shared in `:root` and identical in light and dark (black alpha shadows and
scrims read the same on both canvases):

| Token | Value | Use |
| --- | --- | --- |
| `--overlay-scrim` | `rgba(0, 0, 0, 0.45)` | `.suggest-dialog__backdrop`. |
| `--shadow-pill` | `0 2px 10px rgba(0, 0, 0, 0.12)` | `.suggest-pill`. |
| `--shadow-toast` | `0 6px 20px rgba(0, 0, 0, 0.22)` | `.suggest-toast`. |
| `--shadow-dialog` | `0 18px 48px rgba(0, 0, 0, 0.28)` | `.suggest-dialog__panel`. |
| `--shadow-tooltip` | `0 4px 14px rgba(0, 0, 0, 0.22)` | `.gh-tooltip`. |

Public cards are mostly flat: they get depth from `--line`/`--line-strong`
borders and hairlines. `.site-stats__item` is a plain ruled stat with no fill,
shadow or icon.

### Recap app

| Token | Light | Dark | Use |
| --- | --- | --- | --- |
| `--recap-shadow` | `0 1px 2px rgba(28, 32, 60, 0.05), 0 18px 48px -24px rgba(28, 32, 60, 0.3)` | `0 1px 2px rgba(0, 0, 0, 0.35)` | `.recap-frame` outer shell. |
| `--recap-shadow-raised` | `0 1px 2px rgba(28, 32, 60, 0.05), 0 2px 8px rgba(28, 32, 60, 0.05)` | `0 1px 2px rgba(0, 0, 0, 0.4)` | Panels and raised controls (`.recap-panel`, cards, buttons). |
| `--recap-shadow-menu` | `0 18px 44px -12px rgba(28, 32, 60, 0.24), 0 2px 8px rgba(28, 32, 60, 0.07)` | `0 18px 44px rgba(0, 0, 0, 0.55), 0 2px 8px rgba(0, 0, 0, 0.4)` | Menus and dialogs, including `.recap-dialog__panel`. |
| `--recap-shadow-stats` | `0 12px 26px -20px rgba(0, 0, 0, 0.5)` | same (shared) | Reserved alias; public `.site-stats__item` is flat after the strip pass. |

Recap light shadows use a blue-grey shadow color (`rgba(28, 32, 60, ...)`);
dark shadows use deeper black alpha. `.suggest-dialog` and the public overlay
tokens continue to apply where recap pages use the shared suggest widget.
Fluent's elevation guidance is the layer model (flat, raised, overlay,
dialog); these local shadow recipes remain because copying Fluent shadow
values would change depth.

## Motion

All transitions use `--ease: cubic-bezier(0.2, 0.7, 0.2, 1)` unless noted.
Recap inherits `--ease` from `site.css`, so both surfaces share one easing
curve. Fluent 2 motion uses role-based durations and curves for micro
interactions and larger transitions; Game Hours keeps one custom curve and its
existing durations to avoid changing the feel.

- **Micro feedback (about 0.12–0.18s):** hover, focus, color, border, opacity
  and small transform changes (for example 0.15s on `.suggest-pill`, menu
  items and recap controls; 160ms on `.gh-tooltip`; 0.18s on icon/state
  changes). `#recap-content[aria-busy="true"]` fades at 0.12s ease.
- **Standard movement (about 0.24–0.35s):** button fills and icon nudges
  (0.35s button `translate`, 0.25s skip link, 0.28s `.recap-menu` entry,
  0.32s stats entry, 0.35s recap tiles).
- **Entrance and data drawing (about 0.4–1.1s):** hero rise 0.7s, reveal
  text 0.55s, FAQ open 0.28s, chart bar/line growth 0.6–0.9s, loading
  spinners 1.1s linear infinite.
- **Named keyframes:** site `rise`, `stats-in`, `nudge`, `icon-swap`,
  `faq-open`, `field-shake`, `grow`, `row-in`, `draw`, `dot-in`,
  `check-draw`, `loading-spin`, `vt-out`, `vt-in`, `pulse-confirm`; recap
  `recap-menu-in`, `recap-spin`, `recap-tile`, `recap-rise`, `recap-draw`,
  `recap-grow-y`, `recap-grow-x`, `recap-fade`, `theme-wipe`.
- **Reduced motion:** decorative entrance/keyframe animations are gated by
  `@media (prefers-reduced-motion: no-preference)` where practical. Under
  `@media (prefers-reduced-motion: reduce)`, site rules set animations and
  transitions to none for reveals, stats, buttons, nav, FAQ, loading,
  tooltips and view-transition effects; recap disables menu/tile/spinner and
  theme-wipe motion, and `.reveal` is shown without translate. Theme-switch
  JS in `dashboard.js`/`leaderboard.js` skips the view-transition wipe when
  reduced motion is active.

## Focus and accessibility

### Focus rings

- **Public site:** global `:focus-visible` is `outline: 2.5px solid var(--ink)`
  with `outline-offset: 3px` and `border-radius: 3px`. On `.band`, the outline
  color changes to `--band-ink`. Component-specific rules repeat the 2.5px ink
  outline for `.faq__trigger`, `.field__input` and `.field__toggle`; nav and
  footer links, suggest controls and buttons also strengthen text/border
  colors on focus. `.skip` is a fixed skip link (translated off-screen until
  focused) with a 44px minimum height.
- **Recap:** `.recap-page :focus-visible` is
  `outline: 2.5px solid var(--recap-accent)` with `outline-offset: 2px`.
  Compact chart and grid controls (`.rhythm__zone`, `.leaderboard-heatmap__cell`,
  `.leaderboard-game-button`, `.poster-tile__link`, `.game__link`) use a 2px
  accent outline. `.leaderboard-player-row:focus-visible` highlights the name.
  Programmatic focus targets (`main`, `.state__title`, `#action-note`,
  `#games-title`, `#manage-title`) intentionally remove the outline because
  they are not interactive controls.
- Focus is never removed without a replacement indicator; visible outlines are
  kept outside the control so they remain readable on cards and dark surfaces.

### Contrast and targets

- **4.5:1 text contrast** is a hard rule in `tests/contrast.test.mjs`. It
  computes WCAG relative luminance and checks every real text/background pair
  from the site and recap token blocks, including muted text, error text,
  accent text, band text, status chips, the disabled leaderboard pager and
  breadcrumb separators. `tests/dashboard-a11y.test.mjs` covers additional
  dashboard/leaderboard token and component accessibility checks.
  `tests/web-css.test.mjs` and `tests/uispace-components.test.mjs` guard the
  related CSS rules. CI runs the web tests with `node --test tests/*.test.mjs`.
- The breadcrumb separator uses `--muted`/`--recap-muted` (text roles), not a
  line token. Disabled pager buttons, disabled dashboard buttons, disabled
  game actions and read-only fields use `--recap-soft` and `--recap-muted`
  without opacity dimming. Busy content keeps full text contrast and uses a
  progress cursor only. Recap form fields use a `--recap-muted` border; public
  quiet controls (`.suggest-pill`, `.suggest-close`) use `--line-control` so
  their boundaries meet 3:1. Text on the tinted hero gradient uses
  `--recap-text`; the light accent `#4053d6` keeps chart labels at 4.5:1 over
  the blended gradient overlays. These rules keep text readable in both themes.
- **Target size:** interactive controls use 44px/`2.75rem` minimums where
  applicable (44px on skip link, nav links, stats/CTA controls, footer links,
  suggest pill/close and leaderboard controls; `.btn` uses `min-height: 3rem`;
  many recap buttons use `min-height: 2.75rem` or `44px`). Form controls use
  `touch-action: manipulation` on `.btn` and a visible focus ring.
- **Text/focus alternatives:** the skip link (`aria`/`.skip`) and hidden
  `sr-only` helper are available in `site.css`; focusable controls keep native
  button/link semantics in the templates. Dark and light values are tested,
  not inferred.

## Light and dark theme mapping

| Surface | Light | Dark | Selector/file |
| --- | --- | --- | --- |
| Public site | `:root` tokens | `@media (prefers-color-scheme: dark)` `:root` tokens | `web/css/site.css`; `color-scheme: light dark`; no manual switch. |
| Recap light | `.recap-page` tokens | — | `web/css/recap.css` baseline; `color-scheme: light`. |
| Recap explicit dark | — | `:root[data-theme="dark"] body.recap-page` | Set by `web/js/dashboard.js` and `web/js/leaderboard.js`; stored in `localStorage` as `gamehours.theme`; `color-scheme: dark`. |
| Recap system dark | — | `@media (prefers-color-scheme: dark)` `:root:not([data-theme]) body.recap-page` | Used only when no explicit `data-theme` is set. Its values must match the explicit dark block (asserted by `tests/contrast.test.mjs`). |

Additional mapping rules:

- The site accent `--accent` is `#c6ee4a` in light and softened to `#b9df64`
  in dark; `--accent-ink` changes from `#161a0f` to `#14180c` because both
  stay dark enough on lime.
- The site's page background is `--surface-page` (`body` rule); the recap page
  paints `--recap-canvas` on `.recap-canvas` and the app shell on
  `.recap-frame`. Both set `color-scheme` to keep native controls and
  scrollbars aligned.
- New tokens that are identical in both themes (`--overlay-scrim`,
  `--shadow-pill`, `--shadow-toast`, `--shadow-dialog`, `--shadow-tooltip`,
  `--recap-poster-scrim`, `--recap-poster-scrim-ink`, `--recap-dialog-scrim`,
  `--recap-hatch-line`, `--recap-shadow-stats`) are declared once and are not
  repeated in dark blocks.
- HTML `meta[name="theme-color"]` values in the templates remain the existing
  browser-chrome colors: `#f4f1e8`/`#12150e` on public pages and
  `#f1f1ee`/`#09100d` on dashboard/leaderboard.
- Theme switches on recap pages toggle `data-theme`, `theme-dark`/`theme-light`
  classes and a `theme-switching`/`theme-wipe` view-transition state. Reduced
  motion skips the wipe; CSS disables transitions while switching.

## Reusable token rules

These rules apply to every new or edited component.

### What a new component must use

1. **Use the right scope.** Public-page components use tokens from
   `web/css/site.css` (`:root`). Dashboard/leaderboard components inside
   `.recap-page` use `--recap-*` tokens; shared site components overridden on
   recap pages keep the override in `web/css/recap.css`.
2. **Use role tokens for every color decision:** `--surface-page`,
   `--surface-card`, `--surface-field`, `--ink`, `--muted`, `--line`,
   `--line-strong`, `--line-control`, `--accent`, `--accent-ink`, `--error` on
   the site; `--recap-panel`, `--recap-text`, `--recap-muted`,
   `--recap-faint`, `--recap-line`, `--recap-line-strong`, `--recap-accent`,
   `--recap-accent-soft`, `--recap-on-accent`, `--recap-good`, `--recap-bad`,
   `--recap-warn` in the recap app. For derived tints use `color-mix()` with
   these tokens instead of a new literal color.
3. **Use the scales:** `--text-*`/`--recap-text-*` for type, `--space-*`/
   `--recap-space-*` for spacing where a matching step exists, `--radius`/
   `--recap-radius-*` for shared radii, `--recap-shadow*` and the site shadow
   tokens for elevation, `--ease` for transitions, `--sans`/`--mono` for
   families, and `--focus-ring` or the documented focus tokens.
4. **Keep themes complete.** A semantic token that differs between light and
   dark must be added to the light block and both dark blocks for that scope
   (`:root` dark media, explicit recap dark and system recap dark). A token
   with the same value in both themes is declared once and documented here.
5. **Preserve accessibility:** keep a visible `:focus-visible` outline, keep
   interactive target size at 44px/`2.75rem` or larger, gate decorative motion
   behind `prefers-reduced-motion: no-preference` and disable it under reduce,
   and run `tests/contrast.test.mjs` (or add a real pair check) for new text and
   background combinations.
6. **Use semantic state attributes and existing markup hooks** (for example
   `.recap-page`, `.site-stats`, `.btn--primary`, `.suggest-pill`) rather
   than inventing a parallel component token set. If a component needs local
   variables, define them from shared tokens (as `.btn--primary` does with
   `--btn-hover-bg` and `--btn-hover-ink`).

### What a component must never hard-code

- Never hard-code hex, rgb/rgba, hsl or named palette colors for text,
  backgrounds, borders, statuses, focus rings, overlays or shadows in a
  component rule. This includes one-off shadows and scrims; add a shared token
  in the real token block instead. Use `transparent`/`currentColor` where
  appropriate, and keep `#000` only inside mask-image grayscale stops where it
  is an alpha mask, not a palette color.
- Never copy Fluent 2 palette values or Fluent Web alias values directly into
  a component unless the design owner approves a visual change. Fluent supplies
  the role structure, not replacement colors for the existing brand.
- Never add a raw shadow, poster scrim, dialog scrim or overlay color directly
  in `site.css`/`recap.css`; use `--shadow-pill`, `--shadow-toast`,
  `--shadow-dialog`, `--shadow-tooltip`, `--overlay-scrim`,
  `--recap-poster-scrim`, `--recap-poster-scrim-ink`,
  `--recap-dialog-scrim`, `--recap-shadow`, `--recap-shadow-raised`,
  `--recap-shadow-menu` or `--recap-shadow-stats`.
- Never hard-code font-family strings outside `@font-face` and `--sans`/`--mono`;
  components use the tokens.
- Never duplicate dark-theme values in a new selector when the existing dark
  blocks can carry the override; never put an explicit dark value only in one
  of the two recap dark blocks.
- Never mass-replace spacing or radius literals with a token if the computed
  value differs. If a literal does not match an existing token, either leave
  it for a dedicated visual change or add a documented token and prove the
  computed value is unchanged.
- Never use color alone to communicate status, and never remove a focus outline
  or dim disabled text with opacity when a readable token pair is required.
- Never introduce a new breakpoint or layout constant for a one-off component
  without documenting it here and checking the existing responsive rules.

## Token audit notes

The small token move paired with this document keeps the rendered look
identical:

- In `web/css/site.css`, the suggest pill, suggest toast, suggest dialog
  backdrop/panel and tooltip now use `--shadow-pill`, `--shadow-toast`,
  `--overlay-scrim`, `--shadow-dialog` and `--shadow-tooltip` with the exact
  previous values. `.site-stats`, `.site-stats__head` and `.site-footer__row`
  now use existing spacing tokens for exact-value 0.75rem/1.5rem, 0.5rem and
  1rem/2rem gaps.
- In `web/css/recap.css`, `.poster-tile__time` uses `--recap-poster-scrim` and
  `--recap-poster-scrim-ink`, `.recap-dialog__backdrop` uses
  `--recap-dialog-scrim` and `.recap-hero__hatch` uses `--recap-hatch-line`
  with the exact previous values. `.leaderboard-public .site-stats__item` is
  now flat and uses `--recap-line-strong`; `--recap-shadow-stats` stays
  reserved and is no longer applied.
- `ui-check-shots/before/` and `ui-check-shots/after/` hold the tracked
  representative screenshots used to compare the pages before and after this
  move (`home`, `leaderboard`, `about`; 390px and 1280px; light and dark).

## UI quality pass (29 December 2026)

- The demo page (`/demo`) is the screen used for the before/after critique.
  Its badge text now uses `--band-ink` again (the `.demo-page__bar p` rule was
  overriding it) and the bar, badge, link, frame wrapper and note use the
  spacing tokens (`--space-1`, `--space-2`, `--space-4`, `--space-5`) and the
  radius tokens (`--radius`, `--radius-card`, `--radius-pill`).
- `--recap-warn` is `#6b4812` in the light theme and `#edc07f` in dark so
  stale-warning text passes 4.5:1 on its tinted chip over the hero gradient. `tests/contrast.test.mjs`
  checks the badge pair and the stale chip pairs in both themes.
- `.recap-icon-button` now has `flex: none`, so the theme toggle keeps its
  44px square target when the recap controls are tight.
- The raw-value guard is `scripts/check-css-tokens.mjs`: raw colour literals
  fail outright, and new raw spacing or radius values fail unless they are in
  the frozen `scripts/css-raw-baseline.json` legacy list (947 reviewed one-off
  declarations at the time of this pass). The CI web job runs the guard and
  `tests/css-tokens.test.mjs` checks the same rules.
- The live check found the demo iframe blocked by the root `X-Frame-Options: DENY`
  and `frame-ancestors 'none'` headers. Both now allow same-origin framing only
  (`SAMEORIGIN` and `frame-ancestors 'self'`), so external sites still cannot
  frame the app; `tests/demo-page.test.mjs` guards this.
- Screenshots: `ui-check-shots/quality-pass-before-demo-1280.png`,
  `quality-pass-before-demo-360.png`, `quality-pass-after-demo-1280.png` and
  `quality-pass-after-demo-360.png`.

## Dark-mode finish (29 December 2026)

The dark pass keeps the existing look and changes shared tokens and components:

- **Tint near-black:** the dashboard/leaderboard shell moved from neutral
  `rgb(13, 17, 23)` to the green-tinted `--recap-canvas: #09100d`,
  `--recap-side: #070c0a`, `--recap-bg: #0d1511` and `--recap-panel: #141d18`.
  The public site already used green-tinted `--paper: #12150e` and `--panel: #191d13`.
- **Elevation by lightness:** `--surface-raised` and `--surface-float` are
  `#222a1f` in dark (lighter than `--panel`), so `.suggest-dialog__panel`,
  `.suggest-toast` and `.gh-tooltip` lift off the page. Recap `.recap-menu`,
  `.recap-dialog__panel` and `.rhythm__tip` use `--recap-overlay: #1e2b24`,
  lighter than `--recap-panel`.
- **Dim sidebar/nav:** `--recap-side` is `#070c0a`, darker than `--recap-bg`.
  The public nav uses `--muted` in dark and returns to `--ink` on hover, focus
  and the current page.
- **Soften bright greens/reds:** dark `--accent` is `#b9df64` and `--error` is
  `#e6a394`; recap `--recap-good: #a8c99a`, `--recap-bad: #e5a095` and
  `--recap-warn: #edc07f`. The stale leaderboard dark warn token was fixed to
  match the recap token. All status chips stay at 4.5:1 or more.
- **Text near 90% white:** recap text moved to `--recap-text: #e2eae3`; site
  ink is `#f0efe4` and float ink is `#f0efe4`, not `#fff`. Text passes 4.5:1 on
  every dark surface (`--recap-overlay` included).
- **Font weight:** no dark-only lighter weights were added; existing weights
  keep their checked contrast, and the guard rejects weights 100–300.
- **Dim bright white-background images:** dark-only rules apply
  `filter: brightness(0.86)` to `.shot img[src*='-light']`, `.appshot img`
  and light/app press screenshots. Images stay visible and are never hidden.
- **Lit top edge:** `--edge-top: #5e6d55` and `--recap-edge-top: #466052`
  color the top border of site cards, pages cards, wrapped panels, recap cards,
  menus, dialogs, toasts and tooltips in dark. Light still uses `--line` /
  `--recap-line` for these edges.
- **Hero photo colour and scrim:** the dashboard hero already renders
  `.recap-hero__art` behind the header and shows `.recap-hero__shade` scrim
  (using `--recap-card-rgb: 20, 29, 24` in dark) when `.recap-hero.has-art`
  is set. The dark hero gradient now uses the tinted `#141d18`, `#19241e` and
  `#0b130f` stops. The demo recap has no `heroArtUrl`, so a real photo state was
  not visually exercised in the demo.

### Rendered dark contrast (before → after)

Measured in a fresh Chromium dark-mode context at 1280 px on the rendered
pages: before on the live site, after on the local build with the live API
proxied. Ratios are WCAG contrast ratios. All values remain at or above 4.5:1.

| Page | Target | Before | After |
| --- | --- | --- | --- |
| Home | Hero title | 15.95 | 15.95 |
| Home | Primary button label | 13.49 | 11.84 |
| Home | Muted nav link | 15.95 | 8.14 |
| Home | Help card title (help page) | 14.82 | 14.82 |
| Help | Page title | 15.95 | 15.95 |
| Help | Muted nav link | 15.95 | 8.14 |
| Help | Card title | 14.82 | 14.82 |
| Help | Card note | 7.56 | 7.56 |
| Dashboard | Panel title | 14.64 | 14.04 |
| Dashboard | Panel note | 5.62 | 7.16 |
| Dashboard | KPI value | 14.64 | 14.04 |
| Dashboard | KPI label | 5.62 | 7.16 |
| Dashboard | Sidebar muted link | 6.15 | 8.18 |
| Leaderboard | Page title | 16.02 | 15.68 |
| Leaderboard | Muted nav link | 6.15 | 7.99 |
| Leaderboard | Rank name | 14.64 | 14.04 |
| Leaderboard | Rank value | 5.62 | 7.16 |

Rendered surface checks: dashboard body/canvas moved from
`rgb(13, 17, 23)` to `rgb(9, 16, 13)`; dashboard sidebar from
`rgb(13, 17, 23)` to `rgb(7, 12, 10)`; dashboard panel from `rgb(22, 27, 34)`
to `rgb(20, 29, 24)`; panel top border from `rgb(48, 54, 61)` to
`rgb(70, 96, 82)`; site suggest dialog background from `rgb(25, 29, 19)` to
`rgb(34, 42, 31)` with top border `rgb(94, 109, 85)`; help card top border
from `rgb(43, 49, 34)` to `rgb(94, 109, 85)`.

Screenshots (`ui-check-shots/`): before
`dark-pass-before-{home,help,dashboard,leaderboard}-{1280,360}.png` and after
`dark-pass-after-{home,help,dashboard,leaderboard}-{1280,360}.png`.

Guard: `tests/dark-mode.test.mjs` checks token consistency across site,
recap, leaderboard and critical CSS; light-token snapshots; green-tinted
surfaces; elevation order; sidebar dimming; 4.5:1 text and chip contrast
including the overlay surface; overlay/edge/nav/image rules; the hero art and
scrim; theme-color metadata; and that no old Primer-dark values remain in web
source files. `tests/contrast.test.mjs` and `tests/dashboard-a11y.test.mjs`
were extended for the new surfaces and tokens.

Dark check coverage: all 44 HTML routes plus `/dashboard?demo=1` (45 states)
were opened in fresh dark contexts at 1280 px. All resolved to dark green-tinted
surfaces with no horizontal overflow. `/dashboard` without demo redirects to
`/login`; the signed-in dark recap state is checked at `/dashboard?demo=1`.
The local API proxy returned a 502 for `/api/releases` on `/changelog` and
`/releases`; those two pages still rendered dark and had no other errors. The
live post-deploy check is recorded in the change report.

## In-app 2026 wrapped film (30 December 2026)

The in-app film (`src/wrapped.rs`, `src/wrapped_render.rs`, `src/ui/wrapped.rs`)
is still the fixed paper stage (paper ground, ink text, olive units, lime
highlighter) drawn with Space Grotesk and IBM Plex Mono. The composition is
now an annotated printed page, not a stack of tiles:

- **Concept:** one printed paper page being filled in. The motion verb is
  "print and mark": entries settle, rules and marker strokes wipe in.
- **Scenes:** (1) a factual label (`TIME PLAYED · JAN 1 TO DEC 31, 2026`) and
  the counted total in fixed-width digits, settled by a double lime marker
  stroke under the number; (2) the plain sentence, with the top game marked by
  a lime stroke that draws left to right as the word lands; (3) a receipt-style
  ledger: a featured `MOST PLAYED` row with the top game's real hours and real
  share of the year, then one ruled row per real stat (games, sessions, days in
  a row); (4) a full-width ink sign-off band that wipes up and holds a closing
  line built only from real values (`closing_line`), plus the site and year.
- **Type:** display numbers and the closing line use tight tracking and fixed
  digit cells; mono labels stay tracked and small; the sentence uses normal
  body tracking. A missing or zero value and a zero percent share leave no row
  or text behind.
- **Motion:** one ease family. Entries ease out (words rise 16 px, rows rise
  12 px, 0.45–0.5 s); rules, marker strokes and the band wipe ease in-out
  (0.5–0.85 s). All motion settles by about 18.1 s and the finished page holds
  to 32 s, which is also the reduced-motion still and the PNG poster.
- **References opened for this pass:** Spotify 2026 Wrapped
  (<https://newsroom.spotify.com/2026-wrapped/>,
  <https://newsroom.spotify.com/2026-12-02/2026-wrapped-user-experience/>),
  Spotify's 2025 Wrapped design interview
  (<https://spotifyselects.substack.com/p/designing-2025-wrapped-turning-a>),
  Steam Replay 2026 (public replay page
  <https://store.steampowered.com/replay/76561198096867218/2026>, Steam news
  <https://store.steampowered.com/news/app/593110/view/685272339021037992>,
  Polygon coverage
  <https://www.polygon.com/steam-replay-2026-games-summary-spotify-wrapped/>),
  PlayStation Wrap-Up 2026
  (<https://blog.playstation.com/2026/12/08/relive-your-year-of-gaming-with-playstation-wrap-up-2026-available-starting-this-week/>),
  Apple Music Replay '26
  (<https://www.apple.com/newsroom/2026/11/apple-music-replay-launches-redesigned-highlight-reel-and-all-time-view/>)
  and Letterboxd Year in Review 2025
  (<https://letterboxd.com/year-in-review/>, read through a text proxy because
  direct requests return 403).
- **Blocked:** the signed-in Steam Replay flow (`store.steampowered.com/replay/`
  redirects to Steam login), Letterboxd's personalized summary (sign-in) and
  X/Twitter searches (X needs JavaScript and login, Nitter is offline, Google
  returned 429). No X post was opened, so none is cited.
- **Skills used:** `awwwards` (one concept, every frame a poster, one ease
  family, footer as a closing composition, copy without filler),
  `web-design-guidelines` (keyboard, focus, reduced motion, contrast) and
  `antigravity-design-expert` only for its reduced-motion and smooth-entry
  rules; its glass and floating-card direction was not used because the film
  keeps the flat paper-and-ink look. No image or motion skill was available.

## In-app 2026 wrapped story (31 December 2026)

The default Wrapped screen is now a 10-slide portrait story
(`src/wrapped_story.rs`, `src/wrapped_story_render.rs`, `src/ui/wrapped.rs`)
drawn on the same printed-paper stage: paper ground `#f4f1e8`, ink
`#1c2215`, olive for units and bar fills, and lime `#c6ee4a`, Space Grotesk for display and
body, IBM Plex Mono for tracked labels. No neon, glow, scanlines or pixel
font from the reference clip is used; only its content and order are kept.
The 32-second film from 2.24.0 stays reachable through a quiet "Watch the
32-second film" button in the same screen, with its existing MP4 and PNG
poster exports.

- **Concept:** one printed recap page per slide, with the reference's chrome
  printed in ink: a segmented 10-step bar at the top, a lime square and
  `GAME HOURS WRAPPED`, a real `NN/TT` counter (supported slides only) and a
  ruled footer hint, `TAP TO MOVE ON · HOLD TO PAUSE`.
- **Slides, in order:** Cover; You played; Leaderboard (top 5 plus
  `N more games behind these`); Your #1 (game, hours, share bar, longest
  single run); Marathon (duration, game, weekday and date, start–end time,
  `×N your average session`, and a lime `CROSSED MIDNIGHT` chip when it did);
  Year by month (12 bars, lowest and peak month with hours); Combo (longest
  streak, one square per day, date range, days with at least one session);
  Player type (lime tag, ring for the share of hours, late and early hours,
  and the plain tag rule); Achievements (lime badges with counted values);
  Share card (a printed 1080 × 1350 card plus a `Save image` button that
  writes `gamehours-wrapped-2026-share.png` to the wrapped folder).
- **Real numbers only:** every value comes from the user's own 2026 sessions.
  A slide is skipped when its data cannot support it: no streak of 2 days,
  no games, fewer than 5 games for the leaderboard, no tag rule met, no
  longest session, no month with hours. Badges are shown only when their
  count is above zero: Night Shift (sessions that start after midnight,
  00:00–05:59), Finisher (distinct games with a finished session), Combo
  (longest streak of at least 2 days) and Game Hopper (different games
  played).
- **Player type rules, first match wins:** Night Owl when more than half the
  play hours start after 10 pm (22:00–23:59, plus the late side of the
  player's late/early columns); Weekend warrior when more than half the play
  hours start on Saturday or Sunday; Marathoner when more than half the play
  hours come from sessions of 2 h or more. Late hours count starts from 22:00
  to 05:59 and early hours count starts from 00:00 to 05:59, both against the
  same timed hours total as the rule.
- **Controls:** slides autoplay in 29.0 s when all ten are supported (skipped
  slides shorten the total and the counter shows the real `NN/TT`); tap or
  click the stage, or press Right, for the next slide; hold the stage for
  0.35 s to pause and release to resume; Space plays or pauses, R replays,
  Left and Right step, Home goes to the cover and End holds the share card.
  Under reduced motion each slide stays still at its finished frame and
  moves only when tapped or when Play is pressed.
- **No sound toggle:** the app has no audio output or audio dependency, so
  the reference's sound toggle is omitted instead of faking one.
- **Checks:** the reference web sample returned HTTP 404 and the clip could
  not be attached; only six frames (cover, hours, leaderboard, month bars,
  share card, plus the opening overlay frame) were available, so the top
  game, marathon, combo, player type and achievements layouts follow the
  written slide list and the paper-and-ink system, not a reference frame.
  Storyboard frames at 540 × 960 and the 1080 × 1350 share card were checked
  with seeded sessions (full and stress data) and with an empty home; dark
  and light themes and a 860 × 640 window were checked in the built debug
  app. The MP4 export path was not re-recorded after this change.

## Wrapped-ready popup on app open (31 December 2026)

When a player opens the app and has real 2026 sessions, a popup offers to
open the wrapped story (`WrappedReadyDialog` in `src/dialogs.rs`,
`src/wrapped_notice.rs`, trigger in `src/ui.rs`).

- **Same dialog system:** the popup uses the app's existing modal shell and
  header (`modal`, `modal_header`, `soft_frame`, `primary_button`,
  `secondary_button`, `mono_medium`, `display_font`) with the `calendar-03`
  tile icon, the `WRAPPED` kicker and the title `Your 2026 Wrapped is ready`.
  Nothing new was added to the visual system.
- **Real values only:** the rows come from the same story data as the Wrapped
  screen: hours played, sessions, games, top game with its real hours, and
  the player type when a rule was met. With no 2026 sessions no popup is
  built and nothing is shown.
- **Actions:** `Open Wrapped` closes the popup and opens the Wrapped screen
  (the story view); `Later`, the close button and Escape close it and leave
  the current screen as it was.
- **From any screen:** the trigger runs on app open, waits for the window,
  no other dialog (so the what's-new dialog, when present, goes first) and no
  running game, and does not depend on the current screen.
- **Remembered:** the key `<year>@<build>` is saved in `wrapped_notice.json`
  next to `window.json` when the popup closes, so it returns once per app
  build and once per wrap year, not on every open. A missing, blank or
  unreadable file counts as not shown yet. The file is listed in `wipe.rs`.
- **Checks:** unit tests cover show and remember, a new build, a new wrap
  year, no data, bad files, the dialog rows and actions, the 640 × 600 fit in
  dark and light themes, and Escape. The built debug app was checked on
  separate copies of the data folder: the popup appeared on open in dark and
  light themes, `Open Wrapped` went straight to the story, `Later` stayed on
  the recap, a relaunch did not show it again, an empty home showed no popup
  and wrote no file, and a Settings start screen still showed the popup.
