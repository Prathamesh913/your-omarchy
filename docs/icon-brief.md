# App Icon Brief — "Your Omarchy" / "Omarchy Wrapped"

> Hand this document to an AI image generator, an icon designer, or a coding agent.
> It is self-contained: every color, proportion and constraint needed to produce a
> correct, on-brand icon is stated here.

## 1. Product identity

- **App name (launcher):** Your Omarchy
- **Product name (deck):** Omarchy Wrapped
- **Binary:** `your-omarchy` (with companion `your-omarchy-track`)
- **One-line:** Weekly, monthly and yearly recaps for an Omarchy Linux desktop install.
- **Audience:** Omarchy users (Arch Linux + Hyprland rice). Developers, tinkerers, people who
  care about their setup. They live in terminals, editors and browsers.
- **Tone:** Confident, local-first, slightly witty. "Your receipts." Never corporate, never cute.
- **Platform:** Linux desktop (hicolor icon theme). Sizes 16, 24, 32, 48, 64, 128, 256, 512 px
  plus one scalable SVG. Also used as the window/app icon in GPUI.

## 2. What the app actually does (so the mark means something)

It reads local data (pacman log, git repos, focus time, screen time, clipboard, terminal history,
media, AI agent usage, Omarchy plugins) and renders a **story deck** — full-screen slides that
count up, arrive row by row, with a segmented progress bar and an autoplay timer. Think
"Spotify Wrapped, but for your Linux desktop, in your own theme colors."

Key visual motifs that already exist in the product and should be echoed in the icon:

- A **stacked deck of cards** (peeking card behind the hero card).
- A **terminal prompt** (`>` + blinking cursor) — the app is a terminal-native story.
- An **activity heatmap** (GitHub-contribution style grid of colored squares).
- A **productivity wave** (smooth trend line with a highlighted peak).
- A **gold milestone star** (celebration of a shipped thing / peak day).
- **Window-control jewels** (red / yellow / green dots) — it is a windowed app.
- A **segmented progress bar** along the bottom (the story timer).

## 3. Brand & theme system (important: the icon is theme-aware)

The app is **colored by the user's Omarchy theme**, not by a fixed brand color. The default
(fallback) palette is:

| Token | Hex | Role |
| --- | --- | --- |
| `background` | `#060b1e` | deep navy canvas |
| `darker_background` | `#030610` | bottom of canvas gradient |
| `lighter_background` | `#131a3a` | top of canvas gradient |
| `dark_background` | `#121830` | card surface top |
| `foreground` | `#ffcead` | warm peach text |
| `dark_foreground` (muted) | `#6d7db6` | secondary text / muted strokes |
| `accent` | `#7d82d9` | indigo-violet — primary accent |
| `red` | `#ed5b5a` | window jewel / error |
| `orange` | `#eb8b54` | hue cycle |
| `yellow` | `#e9bb4f` | gold star / highlight |
| `green` | `#92a593` | window jewel / success |
| `cyan` | `#38bdf8` | wave start / terminal cursor |
| `magenta` | `#bb9af7` | wave end / heatmap |

The icon generator must produce a **template** where these tokens are swappable: the script
`scripts/update-theme-icon.py` re-renders the SVG from the active theme's
`~/.local/state/omarchy/current/theme/colors.toml`. Hard-coding a single accent is acceptable
for a raster preview, but the canonical deliverable must keep the gradient stops and accent
fills as named tokens so the theme-set hook can recolor it.

The parent brand (Omarchy) is a **green stepped/L-shape** (`#9ece6a`). Our app is the
indigo-violet sibling — do not reuse the Omarchy green as the dominant hue, but a tiny green
jewel or a single green heatmap cell is a nice nod.

## 4. Canvas & shape

- **Canvas:** 512 × 512 px, square.
- **Container:** a **squircle** — rounded rectangle with corner radius ≈ 108 px (≈ 21% of
  side), 4 px stroke border. This matches the Linux hicolor convention and the existing icon.
- **Safe area:** keep all meaningful content inside a 400 × 400 px centered region; the outer
  ~56 px is gradient + border + ambient glow only.
- **No text in the icon** except the optional `>` prompt glyph (which is a symbol, not type).
  App name lives in the desktop entry, not the glyph.

## 5. Recommended concept — "Terminal Story Deck"

A dark squircle containing a slightly rotated "peek" card behind a hero card. On the hero card:

1. Top bar: three window-control jewels (red, yellow, green) on the left, a thin pill on the
   right, and a gold milestone star in the top-right corner.
2. A terminal prompt line: `>` glyph + a short command bar + blinking cursor.
3. A small activity heatmap grid (2–3 rows of 5–6 rounded squares in varied hues).
4. A productivity wave line rising to a highlighted peak dot.
5. A segmented progress bar along the bottom (three colored segments).

Ambient indigo glow behind the cards. Dark navy gradient background.

This is the **existing** icon's concept and it is on-brand. The new logo may refine it, but
should keep these recognizable beats so users do not lose the app on their dock.

### Alternative concepts (acceptable, but must still read as "recap/terminal")

- **B. Wrapped parcel:** a gift-wrapped terminal window — a card with a ribbon bow. Avoids
  looking like a generic "terminal" icon. (Note: a previous iteration removed the ribbon for
  being too busy; if you bring it back, keep it to one thin accent stroke.)
- **C. Heatmap monogram:** a 4×4 grid of rounded squares whose colors form the silhouette of
  an "O" or a spark. Best for 16 px legibility.
- **D. Wave + star:** minimal — just the trend wave and the gold star on dark navy. Cleanest
  at small sizes, but loses the "deck" identity.

## 6. Color usage rules

- Background is always the **dark navy gradient** (`lighter_background` → `background` →
  `darker_background`), top to bottom. Never a flat color, never light.
- Accent (`#7d82d9`) is the dominant non-background hue: card border, prompt glyph, ambient
  glow, primary progress segment.
- The **gold star** (`#e9bb4f` → `#fde047`) is the single warm focal point; use it once.
- Heatmap cells use the hue cycle: `accent`, `cyan`, `magenta`, `red`, `yellow`, `green`,
  with a couple of dim cells (`#192345`-ish) for rhythm. Never all one color.
- The wave uses the `cyan → accent → magenta` gradient.
- Progress bar segments: accent, cyan, magenta (left to right).
- Window jewels: red, yellow, green — fixed, in that order, left to right.
- Foreground text (if any) is `#ffcead` (warm peach), never pure white.

## 7. Legibility constraints (test these)

- At **16 × 16** and **32 × 32**, the icon must still read as "a dark card with a warm
  highlight." If the heatmap/wave disappear, that is fine — but the squircle silhouette and
  the gold star must survive.
- Minimum stroke width on any line: 3 px at 512 (scales down). Hairlines vanish.
- No detail smaller than 8 × 8 px at 512.
- Contrast: the gold star and accent strokes must be visible against `#060b1e`.
- Test on both a dark panel (Omarchy default) and a light panel; the dark canvas is the
  primary target.

## 8. Theme-awareness contract (for the SVG deliverable)

The canonical SVG must keep these as swappable tokens so `scripts/update-theme-icon.py` can
recolor it:

- `bgGrad` stops: `lighter_background`, `background`, `darker_background`.
- `borderGrad` stops: `accent` (0.75), `muted` (0.35), `darker_background` (0.8).
- `ambientGlow` stops: `accent` (0.32), `magenta` (0.10), `darker_background` (0).
- Card fills/borders: `dark_background`, `darker_background`, `selection`, `accent`.
- Jewels: `red`, `yellow`, `green`.
- Wave: `cyan` → `accent` → `magenta`.
- Star glow: `yellow`.
- Heatmap cells: a fixed sequence of the hue tokens (not theme-swapped beyond the token
  names, so the sequence stays stable).

Provide the SVG with a `<title>Your Omarchy</title>` and a `<desc>` matching the product.

## 9. Deliverables

1. `assets/icon.svg` — 512 × 512, theme-aware tokens (see §8). This is the source of truth.
2. `packaging/icon.svg` — identical copy shipped in the release tarball.
3. Raster exports at 16, 24, 32, 48, 64, 128, 256, 512 px PNG (hicolor layout:
   `~/.local/share/icons/hicolor/<size>x<size>/apps/your-omarchy.png`).
4. Optional: a 1024 × 1024 "master" for store/social use, and a monochrome variant for
   symbolic icon themes (`your-omarchy-symbolic.svg`).
5. If rasterizing, prefer `rsvg-convert` (already a runtime dependency) so the PNGs match
   the SVG exactly.

## 10. Do / Don't

**Do**
- Keep it dark, glassy and terminal-flavored.
- Keep the gold star as the single warm focal point.
- Keep the squircle container and 4 px border.
- Make the silhouette strong enough to survive 16 px.
- Echo at least two of: deck cards, terminal prompt, heatmap, wave, progress bar.

**Don't**
- Don't use the Omarchy green (`#9ece6a`) as the dominant hue — that's the parent brand.
- Don't put the word "Wrapped" or "Omarchy" as text in the glyph.
- Don't use a flat single-color background.
- Don't use pure white (`#ffffff`) for anything except the star's center dot.
- Don't add a ribbon/bow unless it's a single thin accent stroke (a previous version was
  rejected for being too busy).
- Don't make it look like a generic "terminal" or "code" icon — it must read as a
  *recap/story*, which is why the deck cards + star + wave matter.

## 11. Ready-to-paste prompts (for raster generators)

### Midjourney
```
app icon, 512x512, dark navy squircle with rounded corners, a stacked deck of two
glassy terminal-window cards, the front card has red yellow green window dots, a
">" terminal prompt with a blinking cyan cursor, a small colorful activity heatmap
grid, a smooth cyan-to-purple productivity wave with a gold star peak, a segmented
progress bar at the bottom, ambient indigo glow, deep space navy background, warm
peach accents, cinematic, high detail, no text --ar 1:1 --style raw --v 6
```

### DALL·E / GPT image
```
Design a 512x512 Linux desktop app icon for "Your Omarchy", a local-only desktop
recap tool. Dark navy squircle container. Inside: a slightly rotated peek card behind
a hero terminal-window card. Hero card has red/yellow/green window dots, a ">" prompt
with a cyan cursor, a small colorful heatmap grid, a cyan-to-purple trend wave with a
gold star at its peak, and a segmented progress bar. Ambient indigo glow. Warm peach
foreground. No text except the ">" glyph. Theme: dark, glassy, terminal story deck.
```

### Stable Diffusion (SDXL)
```
app icon, squircle, dark navy gradient background #060b1e, stacked glass cards,
terminal prompt ">" with cyan cursor, colorful heatmap grid 3x6, productivity wave
cyan to purple with gold star peak, segmented progress bar red yellow green window
dots, ambient indigo glow #7d82d9, warm peach #ffcead, cinematic lighting, 512x512,
high quality, no text
Negative: light background, flat color, text, logo text, ribbon, cluttered, low contrast
```

## 12. Continuity with the existing icon

The current icon (`assets/icon.svg`, `packaging/icon.svg`) already implements concept §5
and is the baseline. A new logo should be an **evolution, not a reset**: keep the squircle,
the deck cards, the prompt, the heatmap, the wave, the star and the progress bar, and
improve (a) small-size legibility, (b) the silhouette, and (c) the star as the focal point.
If you replace it, keep the theme-aware token names in §8 so `update-theme-icon.py` keeps
working, and regenerate the hicolor PNGs with `rsvg-convert`.

## 13. Reference files

- `assets/icon.svg` — current source icon (512 × 512, theme-aware).
- `packaging/icon.svg` — shipped copy.
- `scripts/update-theme-icon.py` — theme-aware recolorer (defines the token contract).
- `docs/icon-art-concept.jpg` — earlier art-direction study (1024 × 1024).
- `docs/cover.png`, `docs/card.png`, `docs/week.png` — in-app deck/card visuals for tone.
- `~/.config/omarchy/branding/` and `/usr/share/omarchy/branding/` — parent brand assets.
- `~/.local/share/icons/hicolor/*/apps/your-omarchy.png` — installed rasters.
- `~/.local/share/applications/your-omarchy.desktop` — launcher entry (Icon=your-omarchy).

---

*Prepared for: AI logo generation / icon redesign task. Owner: prathamesh913/your-omarchy.*
