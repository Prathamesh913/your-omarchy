# Data sources

What Your Omarchy reads, what each source can actually prove, and where a number is a lower
bound. Everything here is local: the app opens files and asks local services, and makes no
network calls.

Verified against Omarchy 4.5 and Hyprland 0.56. File names below are Omarchy's, not ours; if a
future Omarchy version moves one, `your-omarchy doctor` is the place to notice.

## At a glance

| Data | Source |
| --- | --- |
| Install date, first app, packages, upgrades, biggest install day | `/var/log/pacman.log` and rotated logs |
| Plugins, plugin age, plugins you wrote | `~/.config/omarchy/plugins/*/manifest.json` |
| Screen-time heatmap and totals | `~/.local/state/screentime.json` plus our daily store |
| Focus time per app, workspaces, longest flow | `your-omarchy-track` → `~/.local/state/your-omarchy/` |
| Commits, projects, churn, languages | git repositories under the configured roots |
| Terminal habits | bash, zsh, fish and nushell history files |
| Keybinds, theme, toolkit | `~/.config/hypr/`, `~/.config/omarchy/`, `lazy-lock.json`, `fc-list` |
| Clipboard counts | `~/.local/state/omarchy/clipboard-history.json` (latest 500) |
| AI co-pilots | `~/.local/state/omarchy/agents/usage/*.json` |
| Music | MPRIS players on the session bus |
| Games | `~/.local/state/omarchy/settings/gamedock.json`, Heroic state |

## History — pacman

`/var/log/pacman.log` is the longest-lived trustworthy timeline on an Arch install.

- The first `[PACMAN]` line is the base install; the first user-run `pacman` command is the first
  Omarchy login.
- `[ALPM] installed` and `[ALPM] upgraded` lines are grouped by date for install and upgrade
  counts. The day with the most `installed` lines is the biggest install day.
- The first `pacman -U` from `yay` is usually the first app the user chose rather than the
  installer.
- Rotated logs (`pacman.log.2`, `.3`, …) are read oldest first, so log rotation does not reset the
  install date.

The live ISO may log the base install in UTC and switch to local time afterwards. The app keeps
the recorded offset instead of re-interpreting the timestamp, because converting it can produce a
fake install time an hour or more away from the real one.

## Screen time — `~/.local/state/screentime.json`

Written by Omarchy's Screen Time plugin. The shape is date → hour → minutes of screen-on time:

```json
{ "2026-10-23": { "08": 3, "20": 29, "21": 16, "22": 16, "23": 21 } }
```

Retention is roughly 30 days and there is no per-app breakdown. The yearly deck merges the live
file with the `screen` buckets in `daily/*.json`, so older dates survive after the plugin rotates
them out.

Where neither source has a day, the heatmap draws a ghost cell and the slide reports
`N of M days measured` instead of inventing a value. That is why the year grid can cover the whole
install while the coloured cells start later.

## Focus and app usage

Omarchy's own files do not contain per-app focused-window time. Your Omarchy measures it:

- `your-omarchy-track` listens to Hyprland's `.socket2.sock`. Focus changes and workspace changes
  arrive as events, so intervals are exact to the second rather than sampled.
- Idle and lock come from `loginctl` (`IdleHint`, `LockedHint`). A locked or idle machine does not
  earn focus time.
- Window titles are **off by default** (`store_titles = false`). Titles can contain URLs, file
  names and message previews; only the window class is stored unless the user opts in.
- Workspace events split the open interval, so workspace dwell and the dominant app on each desk
  are measured rather than guessed.
- The tracker and the app itself are filtered out, so opening Your Omarchy cannot make it win
  "most used app".

Per-app history cannot be recovered retroactively. Before tracking was enabled, the deck can show
install, commit and screen-time history, but not which app held focus.

## Clipboard

Omarchy keeps `~/.local/state/omarchy/clipboard-history.json` (plus `clipboard-images/`) and caps
it at 500 entries. Its `capturedAt` field is a weekday and time with no year, so it cannot answer
"how many things did I copy this year".

- The tracker polls the file every 10 seconds, but only reads it when the modification time
  changes. It hashes each entry and adds the number of newly seen entries to the day's
  `clipboard_copies`. Text and images are not copied into our store.
- The yearly slide reads the newest entries live from Omarchy's file to show a screenshot, URL or
  text preview, newest first. Those previews are not written into the daily rollups.
- If Omarchy's file is absent, `cliphist list` is used as a fallback.

## AI agents

`~/.local/state/omarchy/agents/usage/*.json` has one record per agent, with active dates, active
days, message and session counts, and token/model usage.

The app reads the usage record only: it does not read prompts, responses or transcripts. Tokens
are summed across models; an agent with no usage and no prompts is ignored.

## Music

MPRIS players on the session bus expose playback state, artist, title and player identity. The
app counts playback seconds and keeps the player identity, so a slide can say "via Spotify"
instead of implying the music came from nowhere. The soundtrack slide needs at least 10 minutes of
playback; a brief preview does not earn a card.

Music metadata is stored locally in the daily rollup (`media_seconds`, `media_players`,
`media_artists`, `media_titles`). It is not uploaded anywhere.

## Commits and projects

The collector scans built-in roots such as `~/Projects`, `~/dev` and `~/.t3/projects`, plus any
`project_dirs` added in setup or settings.

- Only commits authored by the local git identity count. Unfiltered repository history would
  credit every upstream contributor, not the user.
- Worktrees share one `--git-common-dir` and therefore one history. Repositories are deduplicated
  by that common directory, so five checkouts do not multiply commits and churn by five. Every
  checkout still counts toward the project's `checkouts`.
- Projects are grouped by `origin` URL first, then by the longest repository name that prefixes
  the others, then by the longest shared hyphenated prefix.
- Languages come from an extension scan at depth ≤ 4, skipping `.git`, `node_modules`, `target`,
  `dist`, `build`, `vendor` and `.venv`.

Commits are a lower bound: a repository outside every configured root is invisible, and a commit
made under a different git identity is not counted.

## Terminal history

Bash, zsh, fish and nushell history files are parsed for command volume and the most-used
commands. Each shell has its own dialect — zsh's `: <epoch>:<duration>;` prefix and fish's
`- cmd:` records are handled — and the files are read in place.

Only derived counts reach the deck. Command lines are not copied into the daily store.

## Desktop config and toolkit

- Keybindings are counted from `~/.config/hypr/bindings.conf`, the files it sources, or a shallow
  scan of `~/.config/hypr` when that file is missing. Modifier breakdown and `exec` actions come
  from the same parse.
- The active theme comes from `~/.local/state/omarchy/current/theme.name`; installed themes are
  read from `~/.config/omarchy/themes`.
- Config churn is estimated from timestamped backups beside `~/.config/omarchy` and
  `~/.config/hypr`.
- The toolkit slide looks at `~/.local/bin`, Neovim's `lazy-lock.json`, enabled user services and
  installed fonts.

## Plugins

Each plugin has `~/.config/omarchy/plugins/<id>/manifest.json` with `id`, `name`, `version`,
`author`, `description` and `license`.

- Directory creation time is a good approximation of install date; a git-cloned plugin's first
  commit is used when available.
- "Oldest plugin" means oldest still installed, not first ever installed. A major Omarchy upgrade
  can recreate directories and make the whole set look younger.
- A plugin counts as the user's work only when its manifest identity matches the local git/account
  identity, or when a symlink's canonical target lives inside `$HOME` (a real `omarchy dev link`).
  A vendor plugin symlinked from `/opt` or `/usr/share` is not credited to the user.

Installed plugins can also contribute slides through `wrapped.json` or an executable
`wrapped-provider`; see the README. Those providers run only from the plugin directory and receive
`YOUR_OMARCHY_PLUGIN=<folder id>`.

## Games and app names

`gamedock.json` and Heroic state identify games and favourites. Window classes are not names:
`com.t3tools.T3Code` and `org.omarchy.terminal` are reverse-DNS or toolkit-mangled strings. The app
resolves a class through `StartupWMClass`, the `.desktop` stem, the `Exec` basename and `Name=`, in
that order, and only then splits the class into words.

Icons come from the same lookup. The icon resolver walks hicolor and other theme directories,
prefers `scalable/apps/<name>.svg`, then the largest `NxN/apps/<name>.png`, and also checks
absolute `Icon=` paths, `/usr/share/pixmaps` and `~/.icons`.

## The durable store

Sources rotate; the daily store does not. It lives in `~/.local/state/your-omarchy/`:

```
meta.json               schema and creation date
events.jsonl            raw focus + workspace intervals, 90-day retention
daily/YYYY-MM-DD.json   per-day rollup, kept forever
```

Each daily rollup can carry:

| Field | Meaning |
| --- | --- |
| `focus` | window class → focused seconds |
| `workspaces`, `workspace_focus` | workspace dwell, and the dominant app per workspace |
| `screen` | 24 hourly screen-on minutes |
| `installs`, `upgrades`, `commits` | daily counts from pacman and git |
| `plugins` | plugin ids seen that day |
| `clipboard_copies`, `clipboard_items`, `clipboard_images` | measured copies, and the snapshot size |
| `agents` | agent id → tokens |
| `media_seconds`, `media_players`, `media_artists`, `media_titles` | playback totals and identity |
| `longest_flow_seconds`, `longest_flow_app`, `longest_flow_start` | the day's longest unbroken focus session |
| `sources` | `measured` or `backfilled`, per field |

Raw events are pruned after `retention_days` (default 90) because they are the expensive file.
Daily rollups are never pruned, so a December recap can still describe January.

## Measured, backfilled and lower bounds

Every field records how it got there. Backfill only fills empty fields, so re-running
`your-omarchy backfill` is safe and measured data always wins.

| Number | How it is known | Honest reading |
| --- | --- | --- |
| Install date, package counts | pacman log | exact for as far back as the logs reach |
| Screen time | Omarchy plugin + our store | measured only where a source exists; older days are ghosts |
| Focus per app | Hyprland events | measured from the day tracking started; not retroactive |
| Longest flow | tracker, kept per day | measured; older measured days may fall back to raw events |
| Commits | git, authored only | lower bound: only configured roots and one identity |
| Clipboard copies | hash diff while running | lower bound: only copies observed while the tracker ran |
| Clipboard history | Omarchy's 500-entry file | a window, not a total |
| AI tokens | usage JSON | lower bound: only agents that write a usage file |
| Music | MPRIS | measured only while a player reports playback |
| Plugin age | directory time or git | approximate; "oldest still installed" |

## Privacy boundaries

- No account, no telemetry, no network calls, nothing uploaded.
- Window titles are off by default and only stored when explicitly enabled.
- Clipboard content is hashed for counting; it is not copied into the store.
- Agent prompts and responses are not read; only the usage record is.
- The store and config are plain files under `~/.local/state/your-omarchy` and
  `~/.config/your-omarchy`. Deleting them removes the app's own data; uninstalling is documented in
  the README.
- Plugin providers are local executables and are only run from
  `~/.config/omarchy/plugins/`.

## Known limits

- `pacman.log` rotation and journal retention bound how far back install and boot history can go.
- `screentime.json` and agent usage files are rolling windows; the yearly deck says "tracked since"
  rather than claiming a full year.
- Clipboard history is capped at 500 entries.
- Per-app focus cannot be reconstructed before tracking was enabled.
- A repository outside the configured roots, or a commit under another identity, is not counted.
- `rsvg-convert`, `wl-copy` and `notify-send` are optional; without them the app degrades to SVG
  cards, an on-screen save path, or an in-app reminder.

## Parser notes for contributors

- A Hyprland `bind` line ends with `d`, so a naive "ends with d means a description field" check
  shifts every plain bind by one field. `bindd`, `bindeld` and `bindrd` are the described forms.
- Python's `datetime.isoformat()` on a naive datetime emits no offset, which silently fails
  `chrono`'s RFC 3339 parse and makes every focus interval disappear.
- Window classes are not app names; always resolve through the desktop entry before display.
