# Data sources audit

What actually exists on this machine (Omarchy 4.5.0-3, Hyprland 0.56.2) that a Wrapped app can mine.
Audited 2026-11-22.

## History / origin

| Fact | Source |
| --- | --- |
| Base install time | `/var/log/pacman.log` first `[PACMAN]` line → 2026-07-30 23:33 UTC |
| First Omarchy login | first user-run `pacman` command → 2026-07-31 05:04 IST |
| Package installs / upgrades | `[ALPM] installed` = 1558, `upgraded` = 1807 |
| First app installed by hand | first `pacman -U` from `yay` → `zen-browser-bin`, 2026-07-30 23:43 IST |
| First boot of session | `journalctl --list-boots` (log retention is short — currently back to 2026-10-10) |
| Current version | `omarchy version` → 4.5.0-3 |

Caveat: the live ISO logged the base install in UTC, then the clock switched to IST after install.
Convert that timestamp to local time and you get a fake 05:03 install, so keep the recorded offset.

## Plugins — `~/.config/omarchy/plugins/<id>/`

Each plugin has `manifest.json` (`id`, `name`, `version`, `author`, `description`, `license`).

- Dir `created` time ≈ install date, `git log --reverse` gives the authored date for git-cloned plugins.
- Oldest still installed: `omaconnect` (2026-08-15 15:56), then `omasot` (19:26), `gamedock` (19:55).
  Birth times cluster on 2026-08-15 because the Omarchy 4 ("quattro") upgrade that day re-created
  several plugin directories, so this is "oldest still here", not "first ever installed".
- Authored here (`io.github.prathamesh913.*`): gamedock (2026-08-15), netintel (2026-08-21),
  paper-mode (2026-08-28), app-updates (2026-09-23).
- 11 plugins installed total. `omarchy-plugin-list` / `omarchy-plugin-catalog` exist for the
  marketplace side.

## Screen time — `~/.local/state/screentime.json`

Written by the `omasot` (Screen Time) plugin. Shape:

```json
{ "2026-10-23": { "08": 3, "20": 29, "21": 16, "22": 16, "23": 21 }, ... }
```

Date → hour → minutes of screen-on time. Retention is ~30 days (currently 2026-10-23 → 2026-11-22,
3,961 minutes ≈ 66 h). No per-app breakdown.

The yearly deck merges the live file with the `screen` buckets in `daily/*.json` so older dates
survive after `omasot` rotates them out. Where neither source has a day, the heatmap draws a ghost
cell and the slide reports `39 of 125 days measured` instead of inventing a value. That is why the
year grid can cover the whole install while the coloured cells start later.

## AI agent usage — `~/.local/state/omarchy/agents/usage/*.json`

One JSON per agent (claude, opencode, codex, deepseek, copilot, cursor, grok, …) with
`activeDates`, `activeDays`, `messageCount` per day, token/model usage, limits.

## Claude Code / OpenCode local stores

- `~/.local/state/opencode`, `~/.local/state/claude` style app state dirs
- `~/.bash_history` (65 KB): 296 `clear`, 262 `echo`, 193 `git`, 117 `sudo`, 105 `opencode`, 55 `npm`
- The collector also reads `~/.zsh_history` (stripping `: <epoch>:<duration>;` prefixes) and
  `~/.local/share/fish/fish_history` (`- cmd:` records) whenever they exist.
- No atuin, zsh history or fish history on this box.

## Desktop config / customization

- `~/.config/hypr/bindings.lua` (+ backups with epoch timestamps) — 40 binds
- `~/.local/state/omarchy/current/theme.name` → active theme; `themes/` → aether, ethereal,
  wallhaven-arcane-1, wallhaven-arcane-jinx
- `~/.config/omarchy/shell.toml`, `shell.json` + `shell.json.bak.<epoch>` — bar settings churn
- `~/.config/omarchy/hooks/` — theme-set, post-boot, post-update hooks

## App usage

- `~/.local/share/recently-used.xbel` — last-opened documents/files with timestamps
- `~/.local/share/applications/*.desktop` — 114 installed desktop apps
- `~/.local/state/<app>/` dirs — evidence an app has run (netintel, gamedock, projectdock,
  tensaku, flea, hokum, browse, herdr, fastpotify, voxtype, …)
- **No per-app focused-window time exists in Omarchy's own files.** `omarchy-wrapped-track` now
  samples `hyprctl -j activewindow` every 5 s into `~/.local/state/omarchy-wrapped/focus.jsonl`
  (interval records, checkpointed every 60 s), so the "most used apps" slide is measured from
  the day tracking started. Retroactive per-app numbers are not recoverable.

## Clipboard

- `~/.local/state/omarchy/clipboard-history.json` + `clipboard-images/` — most-copied types,
  capturedAt is only `"Sunday 18:24"` (no year), so counts only.

## Gaming

- `~/.local/state/omarchy/settings/gamedock.json` — favorites
- `~/.local/state/Heroic` — Heroic launcher state

## Notes / caveats

- pacman.log is the only long-lived, trustworthy timeline. Everything else is partial.
- `screentime.json` and agent usage JSONs are 30-day rolling → "this year" slides should say
  "tracked since", not "all year".
- journalctl retention is ~6 weeks, so boot counts are a lower bound.

## Added since the first pass

| Slide | Source | Numbers found |
| --- | --- | --- |
| The 795-package day | `[ALPM] installed` lines grouped by date | Jul 31 = 795, Jul 30 = 273, Aug 8 = 93, Aug 28 = 84 |
| Commits you shipped | `git -C <repo> log --author=$(git config --global user.name)` per repo under `~/Projects` | 25 repos, ~700 authored commits; cine-print-gallery 113. Unfiltered counts are useless here: `ladybird` alone has 82,874 commits. |
| Languages | extension scan, depth ≤ 4, skipping `.git`, `node_modules`, `target`, `dist`, `build`, `vendor`, `.venv` | `.ts` 1333, `.rs` 656, `.tsx` 626, `.py` 570 |
| Keyboard | `~/.config/hypr/bindings.conf` | 33 binds; SUPER 29, SHIFT 25, ALT 9, CTRL 1; all 33 are `exec` |
| Toolkit | `~/.local/bin`, `~/.config/nvim/lazy-lock.json`, `systemctl --user list-unit-files --state=enabled`, `fc-list` | 19 scripts, 50 Neovim plugins, 18 user services, 2,365 fonts |
| Clipboard | `~/.local/state/omarchy/clipboard-history.json` (last 500) | 457 text / 43 images; top hosts: a Vercel blob bucket 71, `x.com` 43, `cineprint.click` 24, `pbs.twimg.com` 24, `github.com` 18 |
| App icons | `Icon=` and `StartupWMClass=` in `.desktop` files, resolved through hicolor/Yaru/Papirus at 256→48 px | PNG only; SVG would need a GPUI asset source |

Two parser traps worth remembering:

- `bind` ends with `d`, so a naive "ends with d means a description field" check shifts every
  plain bind by one field. `bindd`, `bindeld`, `bindrd` are the described forms.
- Python's `datetime.isoformat()` on a naive datetime emits no offset, which silently fails
  `chrono`'s RFC 3339 parse and makes every focus interval disappear.

## The store (Your Omarchy)

`~/.local/state/your-omarchy/` is now the durable layer. Sources rotate; daily files do not.

```
meta.json               schema 1
events.jsonl            focus + workspace intervals, 90-day retention
daily/YYYY-MM-DD.json   per-day rollup, kept forever
```

Each rollup: `focus` (class → seconds), `workspaces`, `screen` (24 hourly minutes), `installs`,
`upgrades`, `commits`, `plugins`, `clipboard_items`, `clipboard_images`, `agents` (id → tokens),
and `sources` (`measured` / `backfilled` per field).

### Backfill results on this machine

`your-omarchy backfill` wrote 79 days (2026-07-30 → 2026-11-21) from:

- commits 58 days — `git log --format=%cs --author=<git user.name>` across 25 repos
- installs 32 days — `[ALPM] installed` grouped by log date
- plugins 9 days — plugin directory birth times
- screen 29 days — `screentime.json` buckets

Measured focus always wins over backfill: `Day::fill_from` only fills empty fields.

### Tracking changes

- The tracker now reads Hyprland's `.socket2.sock` instead of polling `hyprctl` every 5 seconds.
  Intervals are exact, and workspace time comes for free.
- Idle and lock come from `loginctl` (`IdleHint`, `LockedHint`) checked every 5 seconds.
- Window titles are **off by default** (`store_titles = false`): titles leak URLs and file names.
  Only the window class is stored.
- `~/.local/state/omarchy-wrapped/focus.jsonl` is migrated into `events.jsonl` on first run and
  renamed to `.migrated`.

## Period engine (Phase 2)

`Period` (week/month/year) plus `PeriodSummary`, both in `crates/core`.

- Weeks start Monday, ISO-numbered: 2026-11-22 belongs to W47 (Nov 16–22).
- `PeriodSummary::load(store, period)` reads only that period's daily files and aggregates focus,
  workspaces, screen-by-hour, installs, upgrades, commits, plugins and agent tokens.
- `delta()` returns `None` when either side is zero. The deck also skips the comparison unless the
  previous period has at least 60 seconds of focus, so "first tracked week" never renders as a
  fake percentage.
- Weekly decks transpose the heatmap (days as rows, hours across) because 7 columns of 24 rows
  reads as a sliver. Monthly and yearly keep 24 rows.
- The yearly deck still uses the all-time collectors (`Wrapped`); week and month are store-only,
  which is why those two load in milliseconds and do not scan `~/Projects`.

## Load-time cache (Phase 5)

`Wrapped::load` stores a JSON copy of itself in `~/.cache/your-omarchy/wrapped.json` alongside a
hash of every input file's mtime and size. A second launch that finds no changed inputs returns
in milliseconds instead of re-scanning 27 git repositories. The cache is invalidated automatically
when any file changes; deleting `~/.cache/your-omarchy` forces a rebuild.

## Onboarding and trust (Phase 3)

- `~/.local/state/your-omarchy/meta.json` now carries `onboarded`. Missing or false launches
  setup; `your-omarchy setup` forces it; `esc` marks it done and closes.
- Setup writes `~/.config/your-omarchy/config.toml` from the consent toggles and, only when
  tracking is accepted, runs `systemctl --user enable --now your-omarchy-track`. Declining runs
  `disable --now`. `install.sh` deliberately no longer enables the service, so consent comes first.
- The history step calls the same `backfill::run` as the CLI and reports "nothing new" honestly.
- Period decks carry a footer badge built by `slides::period_badge`: `"N of M days measured"`,
  computed from `Day.sources`. Yearly decks have no badge because they read live files rather
  than the store.
- Ready opens `slides::best_period`: this week when it has ≥60s of focus or ≥3 days of data,
  otherwise the current month.

### Layout bug worth remembering

GPUI text with `w_full()` plus `max_w()` measured one width and rendered at another, so a
three-line paragraph reported two lines of height and the button below it overlapped the text.
Removing `max_w` from `body()` and letting the parent constrain width fixed it; `display()` got
`w_full()` for the same reason.

## Period cards and reminder (Phase 4–5)

- `export::write_period` renders the same 1080×1350 card from a `PeriodSummary`: period label,
  focused/screen time, commits, packages, new plugins, and a `"N of M days measured"` footer.
  `--export` inside `recap week|month` picks it automatically.
- `your-omarchy notify` looks at the *previous* complete week, and stays silent unless it has
  days or any focus/commits/installs. Message shape: `W46 · 12h focused · 8 commits`.
  `notify-send` on this machine is currently broken (undefined symbol), and the command degrades
  to printing the message instead of failing.
- `packaging/your-omarchy-weekly.{service,timer}` run Monday 09:00 with `Persistent=true`.
  Onboarding enables/disables the timer from the third consent toggle (`weekly_notice`).
- `packaging/aur/PKGBUILD` builds `your-omarchy-git`; `.SRCINFO` is generated, not hand-written.
- Focus under a minute now renders as `<1m` (or `—` at zero) instead of a dishonest `0m`.

## Data corrections (post-launch feedback)

### App names

Window classes are not names. `com.t3tools.T3Code`, `org.omarchy.terminal` and
`com-abdownloadmanager-desktop-AppKt` are reverse-DNS or toolkit-mangled strings. `icons::lookup`
now matches a class against `StartupWMClass`, the `.desktop` stem, the `Exec` basename and the
`Name=` field, in that order, and only then falls back to splitting the class into words. Icons
and names come from the same lookup, so an app without a PNG still gets its proper name.

### Plugin authorship

`is_authored` treated **any** symlink as the user's work, which credited pre-installed vendor
plugins (`/opt/superwhisper`, `/usr/share/voxtype`) to them. A symlink now only counts when its
canonical target lives inside `$HOME` (a real `omarchy dev link`); otherwise the manifest author or
id must match the local identities.

### Commits and churn

Worktrees share one `--git-common-dir` and therefore one history. The collector was walking each
checkout separately, so five worktrees multiplied commits and churn by five. Repository identity is
now the canonical common git dir: history is counted once, while every checkout still counts toward
the project's `checkouts` number. On this machine: 723 → 309 authored commits, 675,739 → 297,878
insertions.

Projects are grouped by `origin` URL first; otherwise the longest repo name that prefixes the
others (`cine-print-gallery` plus four worktrees); otherwise the longest shared hyphenated prefix.

### Clipboard

Omarchy's `clipboard-history.json` **caps at 500 entries**. The slide showing "500" was the cap, not
a total. The tracker now polls that file (10s, only on mtime change), hashes each entry and adds the
count of newly seen entries to `Day.clipboard_copies`. The card shows that measured total once it
exists, and otherwise says plainly that 500 is a window, not a total.

### Music

The soundtrack slide came from real MPRIS data, but 60 seconds of playback was enough to earn a
whole card, and nothing said where the track came from. The threshold is now 10 minutes, the
caption names the player (`via Spotify`), and `Day.media_players` keeps player identity so the
claim is auditable. `NowPlaying` reads `org.mpris.MediaPlayer2.Identity`.

### Slabs that belonged to no desk

Workspace roles and app rankings now drop Your Omarchy itself, so "mostly Your-omarchy" cannot win
a workspace it was merely opened on.

## Icons (round two)

`icon_path` only looked at four PNG sizes in three themes, so anything that shipped
`scalable/*.svg` fell back to a letter. It now:

- walks every theme directory under `~/.local/share/icons`, `~/.icons`, `/usr/share/icons`,
  Flatpak and Snap exports, preferring `scalable/apps/<name>.svg` and otherwise the largest
  `NxN/apps/<name>.png`;
- checks absolute `Icon=` paths, `/usr/share/pixmaps` and `~/.icons` for both PNG and SVG;
- renders SVG through GPUI's asset source, which the app backs with the filesystem.

Flea (`hicolor/scalable/com.thisisgm.flea.svg`) and RPCS3 (`/usr/share/pixmaps/rpcs3.svg`) both
resolve now. Workspace rows are a typed `Desks` slide carrying the dominant app's name *and* icon,
instead of a pre-formatted string.

## Project folders in setup

`git::detected_roots` lists every root that exists (built-in defaults plus `project_dirs`) with its
repository count. Setup's third step shows that list, and a typed path is validated with `is_dir()`,
appended to `project_dirs`, saved, and the list is rescanned immediately. Backfill runs after this
step, so a folder added in setup is included in the history rebuilt seconds later.

## Retention vs the yearly recap

`events.jsonl` keeps raw focus/workspace intervals for `retention_days` (default 90), because it is
the expensive file. `daily/*.json` is never pruned and carries everything the decks need: focus per
app, workspace dwell and roles, screen minutes, media, clipboard copies, and now the day's longest
flow.

Yearly aggregation therefore reads daily rollups:

- **Most used apps** — `summary::focus_apps(days)`, previously `tracked::collect(events)`.
- **Workspaces and roles** — already daily.
- **Longest flow** — the tracker keeps the current session (30-minute gap tolerance, matching
  `FLOW_GAP_MINUTES`) and stores `longest_flow_seconds/app/start` on the day. If no daily flow exists
  yet (older days), the deck falls back to `store.longest_flow()` from the remaining events.

Before this change the yearly "most used apps" and "longest flow" were silently limited to the last
90 days. Older measured days predate the flow fields, so the first yearly run after upgrading uses
the event fallback until new days accumulate.

## Code roots in settings

`Access::read` includes `git::detected_roots`, so the settings sheet lists every scanned folder with
its repository count. `r` opens an inline field; Enter calls `access::save_project_dir`, which
expands `~`, validates `is_dir()`, deduplicates against configured roots, writes `project_dirs`, and
the list refreshes on the spot. Onboarding uses the same helper.
