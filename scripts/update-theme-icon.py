#!/usr/bin/env python3
"""
Dynamically generates and installs Your Omarchy desktop icons matching
the active Omarchy theme palette (~/.local/state/omarchy/current/theme/colors.toml).
Can be run manually or triggered via Omarchy's theme-set hook.
"""

import os
import sys
import subprocess

def parse_toml(path):
    res = {}
    if not os.path.exists(path):
        return res
    with open(path, "r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or line.startswith("#") or "=" not in line:
                continue
            k, v = line.split("=", 1)
            res[k.strip()] = v.strip().strip('"').strip("'")
    return res

def render_svg(colors):
    bg_top = colors.get("lighter_background", "#151c38")
    bg_mid = colors.get("background", "#0a1028")
    bg_bot = colors.get("darker_background", "#040714")
    accent = colors.get("accent", "#7d82d9")
    muted = colors.get("muted", "#3b497a")
    card_bg_top = colors.get("dark_background", "#121830")
    card_bg_bot = colors.get("darker_background", "#080c1a")
    card_border = colors.get("selection", "#3c4d84")
    red = colors.get("red", "#ed5b5a")
    yellow = colors.get("yellow", "#e9bb4f")
    green = colors.get("green", "#92a593")
    cyan = colors.get("cyan", "#38bdf8")
    magenta = colors.get("magenta", "#bb9af7")

    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">
  <title>Your Omarchy</title>
  <defs>
    <linearGradient id="bgGrad" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="{bg_top}"/>
      <stop offset="50%" stop-color="{bg_mid}"/>
      <stop offset="100%" stop-color="{bg_bot}"/>
    </linearGradient>

    <linearGradient id="borderGrad" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="{accent}" stop-opacity="0.75"/>
      <stop offset="50%" stop-color="{muted}" stop-opacity="0.35"/>
      <stop offset="100%" stop-color="{bg_bot}" stop-opacity="0.8"/>
    </linearGradient>

    <radialGradient id="ambientGlow" cx="50%" cy="50%" r="45%">
      <stop offset="0%" stop-color="{accent}" stop-opacity="0.32"/>
      <stop offset="55%" stop-color="{magenta}" stop-opacity="0.10"/>
      <stop offset="100%" stop-color="{bg_bot}" stop-opacity="0"/>
    </radialGradient>

    <linearGradient id="peekCardBg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="{card_border}"/>
      <stop offset="100%" stop-color="{card_bg_bot}"/>
    </linearGradient>

    <linearGradient id="cardBg" x1="0" y1="0" x2="0.3" y2="1">
      <stop offset="0%" stop-color="{card_bg_top}"/>
      <stop offset="100%" stop-color="{card_bg_bot}"/>
    </linearGradient>

    <linearGradient id="cardBorder" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="{accent}" stop-opacity="0.6"/>
      <stop offset="50%" stop-color="{card_border}"/>
      <stop offset="100%" stop-color="{bg_bot}"/>
    </linearGradient>

    <linearGradient id="waveGrad" x1="0" y1="0" x2="100%" y2="0%">
      <stop offset="0%" stop-color="{cyan}"/>
      <stop offset="50%" stop-color="{accent}"/>
      <stop offset="100%" stop-color="{magenta}"/>
    </linearGradient>

    <filter id="deckShadow" x="-15%" y="-15%" width="130%" height="135%">
      <feDropShadow dx="0" dy="14" stdDeviation="18" flood-color="#000000" flood-opacity="0.8"/>
    </filter>

    <filter id="starGlow" x="-30%" y="-30%" width="160%" height="160%">
      <feDropShadow dx="0" dy="0" stdDeviation="6" flood-color="{yellow}" flood-opacity="0.75"/>
    </filter>
  </defs>

  <rect x="24" y="24" width="464" height="464" rx="108" fill="url(#bgGrad)" stroke="url(#borderGrad)" stroke-width="4"/>
  <circle cx="256" cy="256" r="200" fill="url(#ambientGlow)"/>

  <g filter="url(#deckShadow)">
    <rect x="96" y="72" width="320" height="320" rx="24" fill="url(#peekCardBg)" stroke="{muted}" stroke-width="2" opacity="0.6" transform="rotate(3.5 256 256)"/>
    <rect x="72" y="88" width="368" height="336" rx="26" fill="url(#cardBg)" stroke="url(#cardBorder)" stroke-width="3"/>

    <line x1="72" y1="142" x2="440" y2="142" stroke="{card_border}" stroke-width="2" stroke-opacity="0.6"/>
    
    <circle cx="106" cy="115" r="7" fill="{red}"/>
    <circle cx="130" cy="115" r="7" fill="{yellow}"/>
    <circle cx="154" cy="115" r="7" fill="{green}"/>

    <rect x="194" y="108" width="124" height="14" rx="7" fill="{card_border}" fill-opacity="0.6"/>

    <g transform="translate(406, 115)" filter="url(#starGlow)">
      <path d="M 0 -13 Q 0 0, 13 0 Q 0 0, 0 13 Q 0 0, -13 0 Q 0 0, 0 -13 Z" fill="{yellow}"/>
      <circle cx="0" cy="0" r="2.8" fill="#ffffff"/>
    </g>

    <g transform="translate(104, 168)">
      <path d="M 0 0 L 16 12 L 0 24" fill="none" stroke="{accent}" stroke-width="4.5" stroke-linecap="round" stroke-linejoin="round"/>
      <rect x="28" y="4" width="130" height="16" rx="8" fill="{card_border}" fill-opacity="0.6"/>
      <rect x="168" y="3" width="10" height="18" rx="3" fill="{cyan}"/>
    </g>

    <g transform="translate(104, 222)">
      <rect x="0"   y="0" width="22" height="22" rx="5" fill="{card_border}" fill-opacity="0.35"/>
      <rect x="30"  y="0" width="22" height="22" rx="5" fill="{card_border}" fill-opacity="0.7"/>
      <rect x="60"  y="0" width="22" height="22" rx="5" fill="{accent}"/>
      <rect x="90"  y="0" width="22" height="22" rx="5" fill="{card_border}" fill-opacity="0.35"/>
      <rect x="120" y="0" width="22" height="22" rx="5" fill="{cyan}"/>
      <rect x="150" y="0" width="22" height="22" rx="5" fill="{magenta}"/>

      <rect x="0"   y="30" width="22" height="22" rx="5" fill="{card_border}" fill-opacity="0.7"/>
      <rect x="30"  y="30" width="22" height="22" rx="5" fill="{accent}"/>
      <rect x="60"  y="30" width="22" height="22" rx="5" fill="{magenta}"/>
      <rect x="90"  y="30" width="22" height="22" rx="5" fill="{cyan}"/>
      <rect x="120" y="30" width="22" height="22" rx="5" fill="{red}"/>
      <rect x="150" y="30" width="22" height="22" rx="5" fill="{yellow}"/>

      <rect x="0"   y="60" width="22" height="22" rx="5" fill="{card_border}" fill-opacity="0.35"/>
      <rect x="30"  y="60" width="22" height="22" rx="5" fill="{cyan}"/>
      <rect x="60"  y="60" width="22" height="22" rx="5" fill="{red}"/>
      <rect x="90"  y="60" width="22" height="22" rx="5" fill="{magenta}"/>
      <rect x="120" y="60" width="22" height="22" rx="5" fill="{accent}"/>
      <rect x="150" y="60" width="22" height="22" rx="5" fill="{card_border}" fill-opacity="0.7"/>
    </g>

    <g transform="translate(300, 222)">
      <path d="M 0 74 C 20 40, 45 80, 70 28 C 88 -8, 105 18, 118 6" 
            fill="none" stroke="url(#waveGrad)" stroke-width="5" stroke-linecap="round" stroke-linejoin="round"/>
      <line x1="0" y1="82" x2="118" y2="82" stroke="{card_border}" stroke-width="2.5" stroke-linecap="round" stroke-opacity="0.6"/>

      <circle cx="70" cy="28" r="5.5" fill="{cyan}" stroke="{card_bg_top}" stroke-width="2"/>
      <circle cx="118" cy="6" r="6.5" fill="{yellow}" stroke="{card_bg_top}" stroke-width="2"/>
    </g>

    <g transform="translate(104, 342)">
      <rect x="0" y="0" width="304" height="12" rx="6" fill="{card_border}" fill-opacity="0.4"/>
      <rect x="0" y="0" width="124" height="12" rx="6" fill="{accent}"/>
      <rect x="130" y="0" width="86" height="12" rx="6" fill="{cyan}"/>
      <rect x="222" y="0" width="52" height="12" rx="6" fill="{magenta}"/>
    </g>

    <circle cx="104" cy="382" r="3.5" fill="{accent}"/>
    <circle cx="124" cy="382" r="3.5" fill="{cyan}"/>
    <circle cx="144" cy="382" r="3.5" fill="{magenta}"/>
    <line x1="168" y1="382" x2="240" y2="382" stroke="{card_border}" stroke-width="3" stroke-linecap="round" stroke-opacity="0.7"/>
  </g>
</svg>"""

def main():
    home = os.path.expanduser("~")
    colors_path = os.path.join(home, ".local/state/omarchy/current/theme/colors.toml")
    colors = parse_toml(colors_path)
    svg_data = render_svg(colors)

    dest_dir = os.path.join(home, ".local/share/icons/hicolor/scalable/apps")
    os.makedirs(dest_dir, exist_ok=True)
    svg_file = os.path.join(dest_dir, "your-omarchy.svg")

    with open(svg_file, "w", encoding="utf-8") as f:
        f.write(svg_data)

    # Render raster variants if rsvg-convert is available
    for sz in [16, 32, 48, 64, 128, 256, 512]:
        png_dir = os.path.join(home, f".local/share/icons/hicolor/{sz}x{sz}/apps")
        os.makedirs(png_dir, exist_ok=True)
        png_file = os.path.join(png_dir, "your-omarchy.png")
        subprocess.run(
            ["rsvg-convert", "-w", str(sz), "-h", str(sz), svg_file, "-o", png_file],
            check=False,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )

    # Refresh caches
    subprocess.run(["gtk-update-icon-cache", "-f", "-t", os.path.join(home, ".local/share/icons/hicolor")], check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    subprocess.run(["update-desktop-database", os.path.join(home, ".local/share/applications")], check=False, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    print(f"Your Omarchy icon refreshed for theme (accent: {colors.get('accent', 'default')})")

if __name__ == "__main__":
    main()
