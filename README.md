# Your Omarchy

**Weekly, monthly and yearly recaps for an Omarchy install.** Local-only, in Rust and
[GPUI](https://gpui.rs), coloured by the theme you are running right now.

[![license](https://img.shields.io/badge/license-MIT-7d82d9)](#license)
[![rust](https://img.shields.io/badge/built%20with-Rust-fgcead)](#development)
[![platform](https://img.shields.io/badge/platform-Linux%20%C2%B7%20Hyprland-a3bfd1)](#requirements)

![The yearly deck](docs/cover.png)

**The short version:** [install it](#install), run `your-omarchy setup`, then press `→`.

**Jump to:** [What it is](#what-it-is) · [What it looks like](#what-it-looks-like) ·
[Install](#install) · [First run](#first-run) · [What it reads](#what-it-reads) · [CLI](#cli)

## What it is

Your Omarchy reads the traces your machine already keeps and turns them into a story deck:

- **The year** — the day you wiped the disk, the biggest install day, the apps that took your
  time, the plugins you wrote, the heatmap of your hours, and a share card you can post.
- **The week and month** — shorter, comparative recaps built from the same durable store, so a
  week in November still works in December.
- **Your machine, not a template** — the deck follows your current Omarchy theme: a slow colour
  aurora, film grain, chromatic hero numbers, a generated contour sigil for your archetype, and
  a sticker wall of your top apps at the end.

No account. No network calls. Nothing uploaded. The first launch shows you what it can see and
asks what it may track going forward.

## What it looks like

The yearly deck is the full story. The week and month decks are shorter versions of the same idea.

| | |
| --- | --- |
| **The year, one cell per day** | **Where the time went** |
| ![The year heatmap](docs/heatmap.png) | ![Most used apps](docs/most-used.png) |
| **The longest flow, with its app** | **The toolkit you actually built** |
| ![Longest flow](docs/numbers.png) | ![Toolkit](docs/toolkit.png) |
| **The clipboard, recent first** | **Your archetype** |
| ![Clipboard](docs/clipboard.png) | ![Archetype](docs/archetype.png) |
| **From wiped disk to here** | **The wrap** |
| ![The year timeline](docs/timeline.png) | ![The finale](docs/finale.png) |

A week deck and a month deck:

| | |
| --- | --- |
| ![The week deck](docs/week.png) | ![The month deck](docs/month.png) |

All screenshots use a synthetic demo home; none contain real personal data.

## Install

There are two ways in. Both install the same app, and both leave consent to you.

### Manual install

**From a release — no Rust toolchain:**

Download the latest `your-omarchy-*-x86_64-linux.tar.gz` from
[Releases](https://github.com/prathamesh913/your-omarchy/releases), then:

```sh
tar xzf your-omarchy-*-x86_64-linux.tar.gz
cd your-omarchy-*/
./install.sh
```

Or with the GitHub CLI:

```sh
gh release download --repo prathamesh913/your-omarchy --pattern '*x86_64-linux.tar.gz'
```

Both binaries, the user units, the launcher entry and the icon land in `~/.local`. No Rust, no
root, no AUR.

**From source — for developers:**

```sh
git clone https://github.com/prathamesh913/your-omarchy
cd your-omarchy
./install.sh
```

Needs Rust plus the GPUI build dependencies. On Omarchy/Arch:

```sh
sudo pacman -S --needed base-devel pkgconf clang wayland libxkbcommon \
  libxkbcommon-x11 libx11 vulkan-headers vulkan-icd-loader libxcb fontconfig
```

On another distro, install the equivalent Wayland, xkbcommon, Vulkan and fontconfig packages.

After either manual path, run:

```sh
your-omarchy setup
```

That is where you choose what it may read.

### Or let your agent do it

If you use Claude Code, Codex, Gemini CLI or any other agent with shell access, paste this
block. It installs the binaries, verifies the machine, and stops before anything private is
enabled:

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

The expanded version, with failure handling and a checklist, is in
[docs/agent-setup.md](docs/agent-setup.md).

### What `install.sh` does

- installs `your-omarchy` and `your-omarchy-track` into `~/.local/bin`
- installs the systemd user units for the tracker and the weekly reminder
- adds **Your Omarchy** to your app launcher, with its own icon
- writes `~/.config/your-omarchy/config.toml` if missing
- rebuilds history into daily files

It deliberately **does not start the tracker**. That happens in setup, after you consent.

## First run

![Setup](docs/setup.png)

Five steps:

1. **What this is** — shows the Omarchy version, package log, repositories, screen time, plugins
   and days recorded, so you know what the deck can see.
2. **Consent** — focus tracking, window titles (**off** by default: titles leak URLs and file
   names), and a Monday reminder. Accepting starts `your-omarchy-track`; declining leaves it off.
3. **Where's your code?** — shows every folder already scanned (`~/Projects`, `~/dev`,
   `~/.t3/projects`, …) with its repository count, and lets you type extra roots (a second drive,
   a client folder, a monorepo). They land in `project_dirs` in the config.
4. **History** — folds pacman, git, screen-time buckets and plugin dates into daily files, tagged
   as *backfilled*.
5. **Ready** — opens whichever period has the most to say.

`your-omarchy setup` runs it again. `esc` skips it and enables nothing.

You can change any of these later: press **`s`** in a deck, or run `your-omarchy --settings`.

### Settings & permissions

![Settings and permissions](docs/settings.png)

The three switches are live, not a summary: focus tracking enables/disables
`your-omarchy-track`, window titles rewrites the config, and the weekly reminder
enables/disables the timer. The sheet also shows the retention window, how many days are
stored, and where. Permissions you cannot revoke are not permissions.

The same sheet has **Code roots**: every folder scanned for git repositories, with its repo count,
and **`r`** to add another one (validated and saved to `project_dirs` immediately).

It also has **Replay**: *Yearly Wrapped* rebuilds the full year, *Week 47* replays the most recent
week that actually has data.

## The decks

```sh
your-omarchy                          # yearly Wrapped, fullscreen
your-omarchy recap week               # this week
your-omarchy recap month              # this month
your-omarchy recap year               # same as the default deck
your-omarchy recap week --period 2026-11-16
your-omarchy recap month --period 2026-10
```

`←` `→` or space to move, click the edges to step back or forward, `esc` closes. Slides have a
story timer: the segmented bar fills over six seconds and moves on by itself. `space` pauses while
held and `p` toggles autoplay. Numbers count up; rows arrive one after another. Week and month
decks carry a footer badge — `1 of 7 days measured` — and the yearly deck says
`live sources · since <date>`, so a backfilled guess never looks measured.

Hover a heatmap cell to see its date, hour, minutes active and that day's busiest apps. The yearly
heatmap spans the whole install and leaves ghost cells where screen tracking did not exist yet;
the slide says how many days have real data. Hover a dot on the year's timeline to expand its
full date and detail.

### Share cards

```sh
your-omarchy --export ~/wrapped-2026
your-omarchy --export ~/wrapped-2026 --format story
your-omarchy recap week --export ~/week
your-omarchy recap month --export ~/month --period 2026-10
```

Four shapes, all rendered from the same numbers:

| Format | Size | Use |
| --- | --- | --- |
| `story` | 1080×1920 | stories, phones |
| `square` | 1080×1080 | feed posts |
| `banner` | 1080×1350 | the standard card (default) |
| `terminal` | text + ANSI | paste into a terminal or chat |

`--format all` writes every shape. Each raster format writes an SVG, then a PNG when
`rsvg-convert` is available.

The finale slide carries the same studio: pick a format, copy it with `wl-copy`, or save it
to `~/Pictures/your-omarchy`.

<p align="center">
  <img src="docs/card.png" width="45%" alt="Yearly share card">
  <img src="docs/week-card.png" width="45%" alt="Weekly share card">
</p>

## Archetypes

The yearly deck gives you one of **nine** archetypes. They are not a horoscope: each one is
scored from a different kind of evidence, and the highest score wins. A machine with no history
gets a plain fresh-install readout instead of a made-up personality.

| Archetype | What moves it |
| --- | --- |
| The Rice Demon | keybinds and theme/wallpaper rotation |
| The Nocturnal Architect | late-night screen time plus commits |
| The Bleeding-Edge Cultist | install/upgrade churn and AUR packages |
| The Deep-Focus Monolith | one app taking most of your focus time |
| The AI Synthesist | agent tokens and the number of active agents |
| The Minimalist Hermit | a small package set, few keybinds, terminal-heavy work |
| The Gamer | share of focus time in games |
| The Builder | authored commit volume |
| The Automator | shell command volume |

Weekly and monthly decks use the same nine, but only the signals they can actually measure in
that period (focus, screen time, commits, installs, agents). They never claim to know your
keybind count or package count from a week they did not observe.

### SSH, headless and plain terminals

```sh
your-omarchy tui                   # the yearly deck as an ANSI presentation
your-omarchy tui week              # the current week
your-omarchy recap week --cli      # the same thing for any period
```

`h`/`←` and `l`/`→` move, `space` pauses autoplay, `p` toggles it, `q` quits. Piped output falls
back to plain text with no escape codes.

### Plugin slides

Installed Omarchy plugins can add their own cards to the yearly deck. Drop a `wrapped.json` beside
the plugin's `manifest.json`, or ship an executable `wrapped-provider` that prints the same JSON:

```json
{
  "title": "Netintel",
  "slides": [
    {
      "kicker": "NETINTEL",
      "headline": "34 networks probed",
      "caption": "Every one of them from this machine.",
      "rows": [{ "label": "Busiest band", "value": "5GHz" }]
    }
  ]
}
```

The provider wins when both exist, receives `YOUR_OMARCHY_PLUGIN=<folder id>`, and is only run from
`~/.config/omarchy/plugins/`. Malformed JSON and failing scripts are skipped.

## What it reads

Everything is local. No network calls, nothing uploaded, no account.

| Data | Source |
| --- | --- |
| Install date, first app, packages, upgrades, biggest install day | `/var/log/pacman.log` |
| Oldest plugin, plugins you wrote | `~/.config/omarchy/plugins/*/manifest.json` |
| Screen-time heatmap and totals | `~/.local/state/screentime.json` plus your Omarchy daily store |
| Focus time per app | `your-omarchy-track` → `~/.local/state/your-omarchy/` |
| Commits, projects, churn | `~/Projects/*/.git`, authored commits only, worktrees deduplicated |
| Terminal habits | `~/.bash_history`, `~/.zsh_history`, `~/.local/share/fish/fish_history` |
| Keybinds, theme, toolkit | `~/.config/hypr/`, `~/.config/omarchy/`, `lazy-lock.json`, `fc-list` |
| Clipboard history and copy counts | `~/.local/state/omarchy/clipboard-history.json` (latest 500; the tracker counts new entries) |
| AI co-pilots | `~/.local/state/omarchy/agents/usage/*.json` |
| Music | MPRIS players on the session bus, identity included |

A full audit, including which numbers are lower bounds, is in
[docs/data-sources.md](docs/data-sources.md).

## Under the hood

A yearly recap is easy: read the files that still exist. A weekly recap next month is not,
because screen time and agent usage only keep ~30 days. So Your Omarchy keeps its own store:

```
~/.local/state/your-omarchy/
  meta.json               schema and creation date
  events.jsonl            raw focus intervals, pruned after 90 days
  daily/2026-11-22.json   per-day rollup, kept forever (~3 KB/day)
```

Raw intervals (`events.jsonl`) are pruned after 90 days; **daily rollups are never pruned**. The
yearly slides read the rollups — most-used apps, workspace time and the longest flow are all kept
per day — so a December recap still describes January. Raw events are only used for recomputing
recent detail and for the pre-rollup fallback.

Every field records how it got there:

```json
"sources": { "focus": "measured", "installs": "backfilled" }
```

Backfill never overwrites a measurement (`Day::fill_from` only fills empty fields), so
`your-omarchy backfill` is safe to re-run.

Focus comes from Hyprland's `.socket2.sock` events, not polling, so intervals are exact to the
second. Idle and lock come from `loginctl`.

## CLI

```
your-omarchy [--windowed] [--slide N] [--no-animate]
your-omarchy --version
your-omarchy --settings
your-omarchy recap week|month|year [--period DATE] [--export PATH [--format FORMAT]]
your-omarchy tui [week|month|year] [--period DATE]
your-omarchy recap week|month|year --cli
your-omarchy setup
your-omarchy doctor
your-omarchy backfill
your-omarchy notify
your-omarchy --export PATH [--format FORMAT]
```

`doctor` is the honest one:

```sh
your-omarchy doctor
```

```
Omarchy               4.5.0-3
Hyprland socket       ok
Tracker service       active
Store                 ~/.local/state/your-omarchy · 80 days
Coverage              45 days measured, 35 backfilled

Sources
  pacman            1558 installs, 1807 upgrades
  git               25 repos, 700 authored commits
```

## Configuration

`~/.config/your-omarchy/config.toml`:

```toml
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
```

The `name` is the one shown on the cover. Leave it empty to use your account's real
name, then your global git name, then your login name.

## Requirements

- Omarchy on Hyprland for focus time. Without Hyprland, pacman, git, clipboard and agent data
  still work.
- Optional: `git`, `fc-list`, `rsvg-convert` (PNG cards), `notify-send` (reminders).

## Development

```sh
cargo test        # 129 tests: parsers, store, periods, summaries, archetypes, cards, TUI, track
cargo fmt --all
cargo clippy --workspace -- -D warnings
```

Screenshots use a synthetic home so no real data leaks:

```sh
python3 scripts/demo-env.py /tmp/your-omarchy-demo
HOME=/tmp/your-omarchy-demo USER=demo ./target/release/your-omarchy recap week --period 2026-11-16
```

A manual QA script for every surface is in [docs/testing.md](docs/testing.md).

## Updating

Install the newer tarball the same way. The binaries, units and launcher entry are replaced;
`~/.config/your-omarchy/config.toml` and `~/.local/state/your-omarchy` are left alone, so your
consent choices and history survive. Run `your-omarchy doctor` afterwards to confirm the sources
still resolve.

## Uninstall

```sh
systemctl --user disable --now your-omarchy-track your-omarchy-weekly.timer
rm -f ~/.local/bin/your-omarchy ~/.local/bin/your-omarchy-track
rm -f ~/.config/systemd/user/your-omarchy-*.service ~/.config/systemd/user/your-omarchy-weekly.timer
rm -f ~/.local/share/applications/your-omarchy.desktop
rm -f ~/.local/share/icons/hicolor/scalable/apps/your-omarchy.svg
rm -f ~/.local/share/icons/hicolor/*/apps/your-omarchy.png
rm -f ~/.config/omarchy/hooks/theme-set.d/20-your-omarchy-icon
rm -rf ~/.local/state/your-omarchy ~/.config/your-omarchy ~/.cache/your-omarchy
systemctl --user daemon-reload
```

This removes the store as well. Daily rollups are the only copy of older months, so export any
card you want to keep first.

## License

MIT — see [LICENSE](LICENSE).
