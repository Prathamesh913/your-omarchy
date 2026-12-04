#!/usr/bin/env bash
# Builds both binaries, installs them into ~/.local/bin, enables the tracker, and
# reconstructs whatever history already exists.
set -euo pipefail

cd "$(dirname "$0")"

cargo build --release -p your-omarchy -p your-omarchy-track
install -Dm755 target/release/your-omarchy ~/.local/bin/your-omarchy
install -Dm755 target/release/your-omarchy-track ~/.local/bin/your-omarchy-track
install -Dm644 packaging/your-omarchy-track.service ~/.config/systemd/user/your-omarchy-track.service
install -Dm644 packaging/your-omarchy-weekly.service ~/.config/systemd/user/your-omarchy-weekly.service
install -Dm644 packaging/your-omarchy-weekly.timer ~/.config/systemd/user/your-omarchy-weekly.timer

install -Dm644 packaging/your-omarchy.desktop ~/.local/share/applications/your-omarchy.desktop
install -Dm644 assets/icon.svg ~/.local/share/icons/hicolor/scalable/apps/your-omarchy.svg
if [ -d ~/.config/omarchy/hooks/theme-set.d ]; then
  install -Dm755 scripts/update-theme-icon.py ~/.config/omarchy/hooks/theme-set.d/20-your-omarchy-icon
fi
if command -v python3 >/dev/null 2>&1; then
  python3 scripts/update-theme-icon.py || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database ~/.local/share/applications || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t ~/.local/share/icons/hicolor 2>/dev/null || true
fi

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

systemctl --user daemon-reload

~/.local/bin/your-omarchy backfill

echo
echo "installed. run: your-omarchy"
echo "first launch asks before starting the tracker."

