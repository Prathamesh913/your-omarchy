# Testing Your Omarchy

Everything below is manual and copy-pasteable. Numbers in the expected column come from this
machine, so yours will differ — what matters is the shape, not the digits.

A good order: cheap checks first, then the GUI, then the tracker, then onboarding (because
onboarding changes config and service state).

---

## 0. Automated tests

```sh
cargo test
```

Expected: `129 passed` across `your-omarchy` (34), `your-omarchy-core` (92) and
`your-omarchy-track` (3), zero failures.

What they cover: pacman log parsing (installer sweeps vs user installs), screen-time buckets,
agent token sums, clipboard host counting, plugin author detection, git language tallying, icon
lookup, store round-trips, backfill precedence, config parsing, period boundaries, period
summaries, deltas, deck selection.

```sh
cargo build --release -p your-omarchy -p your-omarchy-track
```

Expected: two binaries; the GUI is roughly 32M, the tracker roughly 6M (unstripped).

---

## 1. CLI surface, without touching real data

Point `HOME` at a scratch directory. Paths and the store are `HOME`-relative, so this is a real
sandbox; pacman's log is still read from `/var/log` because it is system-wide.

```sh
rm -rf /tmp/yo
HOME=/tmp/yo ./target/release/your-omarchy doctor
```

Expected: `Store … 0 days`, `Coverage 0 days measured, 0 days backfilled`, and a warning that the
store is empty. `git 0 repos` and `screentime 0 days` are correct — the scratch home has neither.

```sh
HOME=/tmp/yo ./target/release/your-omarchy backfill
HOME=/tmp/yo ./target/release/your-omarchy backfill
```

Expected: the first run writes ~32 days from the pacman log alone; the second prints
`Backfill: nothing new`. That second line is the idempotency test.

```sh
ls /tmp/yo/.local/state/your-omarchy/daily | wc -l
```

Expected: the same number the first backfill reported.

```sh
./target/release/your-omarchy help
```

Expected: every command — deck, `recap week|month|year`, `setup`, `notify`, `doctor`, `backfill`,
`--export`.

---

## 2. The three decks

```sh
your-omarchy                      # yearly, 19 slides, fullscreen
your-omarchy recap week           # ~4 slides, footer badge
your-omarchy recap month          # ~6 slides, footer badge
your-omarchy recap year           # the same yearly deck by name
```

Check in each deck:

| Action | Expected |
| --- | --- |
| `→`, space, `j`, `l`, click right half | next slide, push-in animation, numbers count up |
| `←`, `k`, `h`, click left half | previous slide |
| `home` / `end` | jump to the cover / finale |
| `tab` | toggle the overview grid; click a tile to jump, `tab`/`esc` closes it |
| story bar | one segment per slide; the current one fills over ~6s and advances |
| hold `space` | autoplay pauses; releasing resumes at the same fill |
| `p` / header toggle | autoplay off/on, header says `PAUSED` or `AUTOPLAY` |
| heatmap hover | popover with full date, hour, minutes active, top apps |
| spine dot hover | expanded popover with full date, title and detail |
| `esc` | window closes (or leaves the overview first) |
| footer dots | current slide is a long pill; decks longer than 20 keep first, last and current visible |
| footer badge (week/month) | `N of M days measured` with an accent dot |
| last slide | `esc closes · tab for overview` hint |

Empty and edge periods:

```sh
your-omarchy recap week --period 2026-03-10   # before the store existed
```

Expected: cover → **"Nothing tracked yet"** with the exact command to start the tracker → outro.

```sh
your-omarchy recap month --period 2026-10
```

Expected: October's own numbers, not today's. Heatmap columns should be days 1–31.

Narrow window / resize:

```sh
your-omarchy --windowed
```

Resize the window narrow. Expected: text wraps and stays inside its block — no paragraph sitting
on top of the element below it. This is the `w_full`/`max_w` measurement bug that used to clip.

Jump straight to a slide:

```sh
your-omarchy recap month --slide 2
```

Expected: opens on the heatmap with `02 / 06` in the header.

Terminal mode, over SSH or any plain TTY:

```sh
your-omarchy tui
your-omarchy tui week
your-omarchy recap week --cli
```

Expected: the same slides with ANSI colour, a progress bar, and single-key navigation. `space`
pauses autoplay, `p` toggles it, `q` quits and restores the cursor. Piping the output
(`your-omarchy tui | head`) prints plain text without escape codes.

Plugin-contributed slide:

```sh
mkdir -p /tmp/yo/.config/omarchy/plugins/demo
printf '%s' '{"title":"Demo","slides":[{"headline":"9 plugin facts","rows":[{"label":"Source","value":"wrapped.json"}]}]}' \
  > /tmp/yo/.config/omarchy/plugins/demo/wrapped.json
HOME=/tmp/yo your-omarchy
```

Expected: a `DEMO` card before the spine and finale. Replace `wrapped.json` with an executable
`wrapped-provider` printing the same JSON and the card updates without reopening setup.

---

## 3. Is the store telling the truth?

```sh
cat ~/.local/state/your-omarchy/meta.json
```

Expected: `schema`, `created_at`, and `onboarded` once you finish setup.

```sh
ls ~/.local/state/your-omarchy/daily | tail -3
python3 -c "
import json,glob
p=sorted(glob.glob('$HOME/.local/state/your-omarchy/daily/*.json'))[-1]
d=json.load(open(p))
print(d['date'], d['sources'])
"
```

Expected: `sources` names each field as `measured` or `backfilled`. Today must show `measured`
for `focus`/`screen` once the tracker has run; July 31 should show `installs: backfilled` with
`installs: 795`.

```sh
your-omarchy backfill     # on real data
```

Expected: `nothing new`, because measured and backfilled days are both already filled.

---

## 4. Tracker, end to end

Install once so the unit exists:

```sh
./install.sh
```

It should print the backfill result and **not** start the tracker.

Now the consent-free manual run, in a terminal you can watch:

```sh
systemctl --user stop your-omarchy-track 2>/dev/null || true
~/.local/bin/your-omarchy-track      # Ctrl+C to stop
```

In another terminal, switch focus. Hyprland 0.56 with Omarchy 4 uses the Lua dispatcher API:

```sh
hyprctl dispatch 'hl.dsp.exec_cmd("alacritty --class testterm")'
sleep 3
hyprctl dispatch 'hl.dsp.window.cycle_next()'
sleep 3
hyprctl dispatch 'hl.dsp.window.cycle_next()'
```

Then:

```sh
tail -3 ~/.local/state/your-omarchy/events.jsonl
```

Expected: intervals named `testterm` and your real apps, each with exact start/end timestamps
(not rounded to 5s). With titles off, `"title":""` for every line.

Check the daily rollup picked it up:

```sh
python3 -c "
import json
d=json.load(open('$HOME/.local/state/your-omarchy/daily/'+__import__('datetime').date.today().isoformat()+'.json'))
print(d['focus'])
"
```

Expected: your test apps with a few seconds each, and `sources.focus = measured`.

**Titles opt-in.**

```sh
printf 'store_titles = true\nretention_days = 90\n' > ~/.config/your-omarchy/config.toml
# restart the tracker, switch windows again
grep -o '"title":"[^"]*"' ~/.local/state/your-omarchy/events.jsonl | tail -3
```

Expected: non-empty titles. Set it back to `false` when done.

**Lock / idle.** Lock the screen (Super+Esc or your lock binding) for a minute. Expected: no
focus interval is open while locked; `hyprlock` never appears in `focus`.

**Crash safety.** `kill -9` the tracker (or `systemctl --user kill -s KILL your-omarchy-track`),
start it again. Expected: the open interval is lost (at
most a minute), everything before it is intact, and new events append normally.

**Service mode.**

```sh
systemctl --user enable --now your-omarchy-track
systemctl --user status your-omarchy-track --no-pager
```

Expected: `active (running)`, restarts after a `kill -9`.

---

## 5. Onboarding

Re-run without wiping anything:

```sh
your-omarchy setup
```

Walk it with the keyboard: `enter` → consent, `1`/`2`/`3` toggle, `enter` → history, `b` to
rebuild, `enter` → ready, `enter` opens the deck **in the same window**.

Check the decisions landed:

```sh
cat ~/.config/your-omarchy/config.toml     # store_titles, weekly_notice, retention_days
systemctl --user is-active your-omarchy-track your-omarchy-weekly.timer
```

Expected: config matches the toggles; tracker active only if you left it on; timer active only if
the reminder is on.

Skip path: `your-omarchy setup`, press `esc`. Expected: window closes and `meta.json` flips
`onboarded` to `true`, so a normal launch opens the deck, not setup.

Force a true first run:

```sh
python3 -c "
import json,pathlib
p=pathlib.Path.home()/'.local/state/your-omarchy/meta.json'
m=json.loads(p.read_text()); m['onboarded']=False; p.write_text(json.dumps(m,indent=2))
"
your-omarchy
```

Expected: setup opens fullscreen with sources listed for this machine.

Failure path worth seeing: run `your-omarchy setup` before `./install.sh`, press `1` to accept
tracking, then `enter`. Expected: the history screen shows the real systemd error and names both
`install.sh` and the `systemctl` command, instead of failing silently.

---

## 5b. Settings & permissions

From any deck, press `s` (or launch `your-omarchy --settings`). Expected: the consent sheet
reopens over the deck with the three switches reflecting reality, not just the config file.

| Test | Expected |
| --- | --- |
| Press `2` | titles flip, message confirms, `store_titles` changes in the config |
| Press `1` | tracker goes `inactive` in `systemctl --user is-active`, titles row greys out with "Needs focus tracking" |
| Press `1` again | tracker returns to `active` |
| Press `3` | `your-omarchy-weekly.timer` enables/disables, config follows |
| Press `r`, type `/tmp`, enter | root appears with `0 repos`, `project_dirs` gains `/tmp` |
| Press `r`, type `/nope`, enter | inline "No folder at /nope." |
| `esc` while editing | leaves the field without closing the sheet |
| Press `y` | a fresh yearly deck opens in the same window |
| Press `w` | the latest completed week with data opens, footer badge included |
| `esc` / `s` | closes the sheet and resumes autoplay |

## 5c. Project folders

In `your-omarchy setup`, the third step lists detected roots with repository counts.

| Test | Expected |
| --- | --- |
| Read the list | `~/Projects`, `~/dev`, `~/.t3/projects` … each with a count |
| Type `/tmp` and press enter | the row appears with `0 repositories`; `project_dirs` in config gains `/tmp` |
| Type `/nope` and press enter | inline "No folder at /nope." and no config change |
| Backspace | edits the field |
| Enter on an empty field | continues to history |

## 6. Share cards

```sh
your-omarchy --export /tmp/yo/year
your-omarchy recap week --export /tmp/yo/week
your-omarchy recap month --export /tmp/yo/month --period 2026-10
```

Expected: each prints a `.png` path and leaves an `.svg` beside it. Open the PNGs: 1080×1350,
year/week/month variants, and the period cards carry `N of M days measured` at the bottom.

Fallback without rasteriser:

```sh
PATH=/nonexistent ./target/release/your-omarchy recap week --export /tmp/yo/no-rsvg
```

Expected: prints the `.svg` path instead, and the SVG opens in a browser.

---

## 7. Weekly reminder

```sh
your-omarchy notify
```

Expected: the message (`W46 · … focused · … commits`) plus a note that `notify-send` is
unavailable when libnotify is broken. On a working libnotify you get a desktop notification
instead.

```sh
systemctl --user list-timers | grep your-omarchy
systemctl --user start your-omarchy-weekly.service
journalctl --user -u your-omarchy-weekly.service -n 20 --no-pager
```

Expected: a Monday 09:00 timer with `Persistent=true`; the oneshot service runs and logs either
the notification or the fallback message.

Disable it from setup (toggle 3) and confirm the timer goes inactive.

---

## 8. Packaging and the release tarball

```sh
bash -n install.sh
bash -n packaging/release-install.sh
./scripts/package-release.sh 0.4.1
```

Expected: `dist/your-omarchy-0.4.1-x86_64-linux.tar.gz` plus a `.sha256`.

Test the tarball's installer without touching your real install:

```sh
rm -rf /tmp/reltest /tmp/release && mkdir -p /tmp/release
tar -xzf dist/your-omarchy-*-x86_64-linux.tar.gz -C /tmp/release
HOME=/tmp/reltest /tmp/release/your-omarchy-0.4.1/install.sh
ls /tmp/reltest/.local/bin
HOME=/tmp/reltest /tmp/reltest/.local/bin/your-omarchy doctor | head -3
HOME=/tmp/reltest /tmp/reltest/.local/bin/your-omarchy --version
cat /tmp/reltest/.config/your-omarchy/config.toml
```

Expected: both binaries, the units, the `.desktop` file, the icon and a config file under
`/tmp/reltest`; `--version` prints `0.4.1`; `doctor` reports the backfilled days from the host's
pacman log, not an empty store.

The GitHub workflow at `.github/workflows/release.yml` builds this tarball on every `v*` tag and
attaches it to the release.

## 9. Failure modes

| Test | Expected |
| --- | --- |
| `HOME=/tmp/empty your-omarchy doctor` | warnings, no crash, real pacman log still read |
| delete `~/.config/your-omarchy/config.toml` | defaults: titles off, reminder on, 90-day retention |
| corrupt one daily file (`echo '{' > …/daily/…json`) | deck skips that day; `doctor` still runs |
| unset `HYPRLAND_INSTANCE_SIGNATURE` | doctor says socket missing; tracker loops quietly instead of exiting |
| a machine with no `~/Projects` | commits slide absent, everything else intact |
| no `~/.bash_history` | terminal slide absent |
| `--slide 999` | clamps to the last slide instead of panicking |

---

## 10. Reset

```sh
# re-run onboarding without losing data
your-omarchy setup

# wipe everything this tool owns
rm -rf ~/.local/state/your-omarchy ~/.config/your-omarchy
systemctl --user disable --now your-omarchy-track your-omarchy-weekly.timer

# undo the install
rm -f ~/.local/bin/your-omarchy ~/.local/bin/your-omarchy-track
rm -f ~/.config/systemd/user/your-omarchy-*.service ~/.config/systemd/user/your-omarchy-weekly.timer
systemctl --user daemon-reload
```

Nothing outside `~/.local/state/your-omarchy`, `~/.config/your-omarchy` and those binaries is
written by this project.
