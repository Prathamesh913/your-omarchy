#!/usr/bin/env python3
"""Install the Your Omarchy mark and refresh the icon caches.

The mark is deliberately fixed: a bold Y on a warm cream field. It does not
recolor with the desktop theme, because an app icon is a recognition cue before
it is decoration. The Omarchy theme hook still calls this script so the SVG and
the raster sizes stay in sync after an update.
"""

import os
import shutil
import subprocess

SVG = """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 512 512" width="512" height="512">
  <title>Your Omarchy</title>
  <desc>A warm cream rounded square with a bold navy Y.</desc>
  <rect x="20" y="20" width="472" height="472" rx="112" fill="#F2D39B"/>
  <path d="M146 148 L256 268 L366 148 M256 268 L256 388" fill="none" stroke="#0B1020" stroke-width="76" stroke-linecap="round" stroke-linejoin="round"/>
</svg>
"""


def main() -> None:
    home = os.path.expanduser("~")
    icons = os.path.join(home, ".local/share/icons/hicolor")
    svg_file = os.path.join(icons, "scalable/apps/your-omarchy.svg")
    os.makedirs(os.path.dirname(svg_file), exist_ok=True)
    with open(svg_file, "w", encoding="utf-8") as f:
        f.write(SVG)

    if shutil.which("rsvg-convert"):
        for size in (16, 32, 48, 64, 128, 256, 512):
            png_dir = os.path.join(icons, f"{size}x{size}/apps")
            os.makedirs(png_dir, exist_ok=True)
            subprocess.run(
                [
                    "rsvg-convert",
                    "-w",
                    str(size),
                    "-h",
                    str(size),
                    svg_file,
                    "-o",
                    os.path.join(png_dir, "your-omarchy.png"),
                ],
                check=False,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )

    if shutil.which("gtk-update-icon-cache"):
        subprocess.run(
            ["gtk-update-icon-cache", "-f", "-t", icons],
            check=False,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
    if shutil.which("update-desktop-database"):
        subprocess.run(
            [
                "update-desktop-database",
                os.path.join(home, ".local/share/applications"),
            ],
            check=False,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )

    print("Your Omarchy icon refreshed.")


if __name__ == "__main__":
    main()
