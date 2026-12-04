# Set up with an agent

Your Omarchy is a local-only app. An agent can install it, but it should not grant permissions on
your behalf. The prompt below installs the binaries and verifies the machine, then stops before
the tracker or any private data source is enabled.

Use it with Claude Code, Codex, Gemini CLI, or any agent that can run shell commands. Replace
nothing: the repository URL is already in the prompt.

## The prompt

```text
Set up "Your Omarchy" (https://github.com/prathamesh913/your-omarchy) on this Omarchy machine.

Rules:
- Do not upload, sync or publish anything. This app is local-only.
- Do not enable focus tracking, window titles or reminders. I will grant consent myself.
- Ask me before running sudo, and do not touch config outside ~/.local, ~/.config/your-omarchy and the systemd/launcher entries this install needs.

Steps:
1. Confirm this is Omarchy on Hyprland. Show `hyprctl version` and the Omarchy version.
2. Install the latest release (no Rust toolchain needed):
   gh release download --repo prathamesh913/your-omarchy --pattern '*x86_64-linux.tar.gz'
   tar xzf your-omarchy-*-x86_64-linux.tar.gz
   cd your-omarchy-*/
   ./install.sh
   If `gh` is unavailable, use the latest tarball from
   https://github.com/prathamesh913/your-omarchy/releases/latest with curl.
   Only if no release exists, fall back to:
   git clone https://github.com/prathamesh913/your-omarchy
   cd your-omarchy && ./install.sh
   For the source fallback, install the build dependencies listed in the README first.
3. Run `your-omarchy doctor` and show me the complete output.
4. Stop here. Do not run `your-omarchy setup` and do not start the tracker. Tell me to run
   `your-omarchy setup` myself so I can choose what to share.
```

## What should happen

The install lands in your home directory only:

| Path | What |
| --- | --- |
| `~/.local/bin/your-omarchy` | the app |
| `~/.local/bin/your-omarchy-track` | the background tracker |
| `~/.config/systemd/user/your-omarchy-*.service` | user units |
| `~/.local/share/applications/your-omarchy.desktop` | launcher entry |
| `~/.local/share/icons/hicolor/scalable/apps/your-omarchy.svg` | icon |

The tracker unit is installed but **not started**. `your-omarchy doctor` should show
`Tracker service: inactive` until you finish setup.

## After the agent finishes

Run setup yourself:

```sh
your-omarchy setup
```

Setup is where consent lives:

- **Focus tracking** starts the tracker. Without it, weekly and monthly decks only have
  backfilled data.
- **Window titles** are off by default. They can contain URLs and file names.
- **Weekly reminder** enables the Monday timer.

You can reopen the same sheet at any time with `s` in a deck or:

```sh
your-omarchy --settings
```

## Source fallback dependencies

The release tarball needs no compiler. The source fallback needs Rust plus the GPUI system
libraries. On Omarchy/Arch:

```sh
sudo pacman -S --needed base-devel pkgconf clang wayland libxkbcommon \
  libxkbcommon-x11 libx11 vulkan-headers vulkan-icd-loader libxcb fontconfig
```

Optional, for the extras:

```sh
sudo pacman -S --needed librsvg libnotify
```

`rsvg-convert` (from `librsvg`) turns share cards into PNG. Without it, cards still export as
SVG. `notify-send` (from `libnotify`) is used for the weekly reminder; if it is unavailable, the
command prints the reminder instead.

## Troubleshooting

**`your-omarchy: command not found`** — `~/.local/bin` is not on `PATH`. Add it to your shell
config or run `~/.local/bin/your-omarchy`.

**The window opens but the year deck is empty** — run `your-omarchy doctor`. On a new install,
history is folded in during setup. `your-omarchy backfill` can rebuild it.

**No focus time** — the tracker is stopped. Run `your-omarchy setup` and accept focus tracking,
or `systemctl --user enable --now your-omarchy-track`.

**No PNG share card** — install `librsvg`; the app falls back to SVG.

**A release download fails** — use the source fallback in the prompt. The release workflow is
the only place prebuilt binaries come from.

## Uninstall

```sh
systemctl --user disable --now your-omarchy-track your-omarchy-weekly.timer
rm -f ~/.local/bin/your-omarchy ~/.local/bin/your-omarchy-track
rm -f ~/.config/systemd/user/your-omarchy-*.service
rm -f ~/.local/share/applications/your-omarchy.desktop
rm -f ~/.local/share/icons/hicolor/scalable/apps/your-omarchy.svg
rm -rf ~/.local/state/your-omarchy ~/.config/your-omarchy
```

This removes the store as well. Daily rollups are the only copy of older months, so export any
card you want to keep first.
