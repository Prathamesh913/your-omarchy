#!/usr/bin/env bash
# Installs prebuilt binaries from a GitHub release tarball. No Rust toolchain.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"

install -Dm755 "$here/your-omarchy" "$HOME/.local/bin/your-omarchy"
install -Dm755 "$here/your-omarchy-track" "$HOME/.local/bin/your-omarchy-track"

for unit in your-omarchy-track.service your-omarchy-weekly.service your-omarchy-weekly.timer; do
  install -Dm644 "$here/$unit" "$HOME/.config/systemd/user/$unit"
done

install -Dm644 "$here/your-omarchy.desktop" "$HOME/.local/share/applications/your-omarchy.desktop"
install -Dm644 "$here/icon.svg" "$HOME/.local/share/icons/hicolor/scalable/apps/your-omarchy.svg"

if [ ! -f "$HOME/.config/your-omarchy/config.toml" ]; then
  install -Dm644 /dev/null "$HOME/.config/your-omarchy/config.toml"
  cat > "$HOME/.config/your-omarchy/config.toml" <<'CFG'
# Name shown on the cover. Leave empty to use your account's real name,
# then your git name, then the login username.
name = ""
# Window titles can contain URLs and file names, so they are off by default.
store_titles = false
# Monday morning nudge when last week's recap is ready.
weekly_notice = true
# Raw events are pruned after this many days; daily rollups are kept forever.
retention_days = 90
# Animate slides and the ambient aurora. Off for reduced motion.
animate = true
CFG
fi


if [ -f "$here/update-theme-icon.py" ] && [ -d "$HOME/.config/omarchy/hooks/theme-set.d" ]; then
  install -Dm755 "$here/update-theme-icon.py" "$HOME/.config/omarchy/hooks/theme-set.d/20-your-omarchy-icon"
fi
if command -v python3 >/dev/null 2>&1 && [ -f "$here/update-theme-icon.py" ]; then
  python3 "$here/update-theme-icon.py" || true
fi

systemctl --user daemon-reload || true
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$HOME/.local/share/applications" || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
fi

"$HOME/.local/bin/your-omarchy" backfill || true

echo
echo "installed to ~/.local/bin"
echo "run 'your-omarchy' from your launcher or a terminal."
echo "the first launch asks before starting the tracker."
