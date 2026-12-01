# App icon

The mark is a bold **Y** on a warm cream rounded square. Two colours, one glyph,
no gradient, no shadow, no text. It is the simplest element that still belongs
to the product: Your Omarchy starts with Y, and the launcher already carries the
name.

![The icon](../assets/icon.svg)

## Why this replaced the old mark

The previous icon tried to show the whole product at once — a terminal window,
traffic-light dots, a heatmap, a waveform, a progress bar and a celebration
star. At 128 px it was a story. At 32 px it was a dark smudge with coloured
specks, especially beside an icon as direct as YouTube's play button.

Recognition beats description. A single letter survives 16 px, a crowded dock
and a coloured desktop wallpaper. Detail can live in the app; the icon only has
to be findable.

## Spec

- Canvas: `512 × 512`; rounded square from `20,20` to `492,492`, radius `112`.
- Field: `#F2D39B` (warm cream).
- Glyph: `#0B1020` (deep navy).
- Y: stroke width `76`, round caps and joins. Arms from `146,148` and `366,148`
  meet at `256,268`; the stem ends at `256,388`.
- No border. No drop shadow. No inner glow. No second colour.

The glyph is a path, not a font, so every renderer gets the same shape.

## Files

| File | Purpose |
| --- | --- |
| `assets/icon.svg` | source of truth |
| `packaging/icon.svg` | identical copy shipped in the release tarball |
| `scripts/update-theme-icon.py` | writes the SVG and raster sizes, then refreshes caches |

`install.sh` and `packaging/release-install.sh` both install the SVG to
`~/.local/share/icons/hicolor/scalable/apps/your-omarchy.svg`. The desktop entry
refers to it as `Icon=your-omarchy`.

## Theme behaviour

The icon is intentionally **not** recoloured by the active Omarchy theme. The
theme hook still runs `update-theme-icon.py`, but only to keep the SVG and PNG
sizes present after an update. A changing brand mark is a changing identity;
the app already follows the theme everywhere else.

## Rules

- Do not add a second glyph, a card outline, a progress bar or a terminal prompt
  back into the tile. Those are slide material, not icon material.
- Do not use gradients for the field or the Y. Flat colour is what survives a
  16 px render and a lossy screenshot.
- Test at `16`, `24`, `32`, `48` and `128` px. If the Y is not readable at 16,
  the change is too detailed.
- Keep at least 20 px of clear space inside the 512 canvas; launchers add their
  own padding and shadows.
- The cream field is deliberate: it separates the icon from dark docks and
  wallpapers. A dark tile with a light glyph is the old failure mode.

## Earlier study

`docs/icon-art-concept.jpg` is the rejected art-direction study. It is kept as a
record of the direction, not as a target. The black-and-neon card scene and the
detailed deck window are exactly what the Y replaced.
