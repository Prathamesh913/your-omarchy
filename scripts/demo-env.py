#!/usr/bin/env python3
"""Build a synthetic HOME so screenshots show believable data instead of mine.

    python3 scripts/demo-env.py /tmp/your-omarchy-demo

Then run the app against it:

    HOME=/tmp/your-omarchy-demo USER=demo ./target/release/your-omarchy recap week --period 2026-11-16
"""

import datetime as dt
import json
import os
import pathlib
import random
import shutil
import subprocess
import sys

ROOT = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "/tmp/your-omarchy-demo")
TODAY = dt.date.today()
USER = "demo"
random.seed(7)

APPS = [
    ("zen", "browser", 2.6),
    ("Alacritty", "terminal", 1.9),
    ("com.mitchellh.ghostty", "terminal", 0.9),
    ("spotify", "music", 0.7),
    ("mpv", "video", 0.4),
]
AUTHORED = [
    ("io.github.demo.quicknotes", "Quick Notes", "2026-08-19"),
    ("io.github.demo.launcher", "Launcher", "2026-09-02"),
    ("io.github.demo.powerwatch", "Power Watch", "2026-10-11"),
]
THIRD_PARTY = [
    ("omaland", "Omaland", "Bobby"),
    ("omaconnect", "OmaConnect", "Jitendra"),
    ("omasot", "Screen Time", "Kamal"),
    ("plugin-updates", "Plugin updates", "szalikdev"),
]


def write(path: pathlib.Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


def day_file(date: dt.date, index: int) -> dict:
    focus = {}
    for name, _, weight in APPS:
        minutes = int(weight * random.randint(90, 260))
        focus[name] = minutes * 60

    screen = [0] * 24
    for hour in range(8, 24):
        if random.random() < 0.75:
            screen[hour] = random.randint(18, 58)

    return {
        "date": date.isoformat(),
        "focus": focus,
        "workspaces": {"1": sum(focus.values()) // 2, "2": sum(focus.values()) // 4},
        "screen": screen,
        "installs": random.choice([0, 0, 1, 2, 4, 7]),
        "upgrades": random.choice([0, 0, 0, 3, 9]),
        "commits": random.choice([0, 1, 2, 3, 5, 8, 12]),
        "plugins": [],
        "clipboard_copies": random.randint(0, 6),
        "agents": {"opencode": random.randint(20_000, 400_000)},
        "sources": {"focus": "measured", "screen": "measured"},
    }


def store(root: pathlib.Path) -> None:
    daily = root / ".local/state/your-omarchy/daily"
    for offset in range(45):
        date = TODAY - dt.timedelta(days=offset)
        data = day_file(date, offset)
        if date.isoformat() in {plugin[2] for plugin in AUTHORED}:
            data["plugins"] = [
                name for _, name, day in AUTHORED if day == date.isoformat()
            ]
        write(daily / f"{date.isoformat()}.json", json.dumps(data, indent=2))

    write(
        root / ".local/state/your-omarchy/meta.json",
        json.dumps(
            {"schema": 1, "created_at": "2026-08-12T05:04:00+05:30", "onboarded": False},
            indent=2,
        ),
    )

    events = []
    for offset in range(7):
        date = TODAY - dt.timedelta(days=offset)
        hour = 9
        for name, _, weight in APPS:
            start = dt.datetime.combine(date, dt.time(hour, 0)).astimezone()
            length = int(weight * random.randint(600, 2400))
            end = start + dt.timedelta(seconds=length)
            events.append(
                {
                    "kind": "focus",
                    "start": start.isoformat(),
                    "end": end.isoformat(),
                    "name": name,
                    "title": "",
                }
            )
            hour += 1
    write(
        root / ".local/state/your-omarchy/events.jsonl",
        "\n".join(json.dumps(event) for event in events) + "\n",
    )


def pacman_log(root: pathlib.Path) -> None:
    lines = [
        "[2026-08-11T23:31:00+0000] [PACMAN] Running 'pacman -b /mnt//var/lib/pacman/ -r /mnt -Sy --noconfirm base sudo linux-firmware'",
        "[2026-08-11T23:33:00+0000] [ALPM] installed glibc (2.43-2)",
        "[2026-08-11T23:33:00+0000] [ALPM] installed linux-firmware (20260801-1)",
        "[2026-08-12T05:04:00+0530] [PACMAN] Running 'pacman -S --noconfirm --needed gum'",
        "[2026-08-12T05:20:00+0530] [PACMAN] Running 'pacman -U --needed --noconfirm /home/demo/.cache/yay/zen-browser-bin/zen-browser-bin-1.2.3-1-x86_64.pkg.tar.zst'",
        "[2026-08-12T05:20:00+0530] [ALPM] installed zen-browser-bin (1.2.3-1)",
    ]

    install_total = 8
    upgrade_total = 3
    for offset in range(45):
        date = TODAY - dt.timedelta(days=offset)
        count = random.choice([0, 0, 2, 5, 9, 14, 23])
        upgrades = random.choice([0, 1, 3, 6, 11])
        install_total += count
        upgrade_total += upgrades
        for index in range(count):
            lines.append(
                f"[{date.isoformat()}T1{index % 10}:00:00+0530] [ALPM] installed demo-pkg-{index} (1.{index}-1)"
            )
        for index in range(upgrades):
            lines.append(
                f"[{date.isoformat()}T1{index % 10}:00:00+0530] [ALPM] upgraded demo-pkg-{index} (1.{index}-1 -> 1.{index + 1}-1)"
            )

    for name in [
        "obsidian-bin",
        "spotify",
        "localsend-bin",
        "zen-browser-bin",
        "heroic-games-launcher-bin",
    ]:
        lines.append(
            f"[2026-09-0{len(name) % 9 + 1}T12:00:00+0530] [PACMAN] Running 'pacman -U --needed --noconfirm /home/demo/.cache/yay/{name}/{name}-1.0-1-x86_64.pkg.tar.zst'"
        )

    # A few font packages installed after the base image so the toolkit slide
    # can show the user-added vs pre-installed distinction.
    for index, package in enumerate(
        ["ttf-demo-serif", "ttf-demo-mono", "noto-fonts-extra"]
    ):
        lines.append(
            f"[2026-08-{15 + index}T12:00:00+0530] [ALPM] installed {package} (1.0-1)"
        )

    # Keep the counts the parser will read consistent with the totals above.
    write(root / "var/log/pacman.log", "\n".join(lines) + "\n")
    print(f"  pacman: {install_total + 8} installs, {upgrade_total} upgrades")


def screentime(root: pathlib.Path) -> None:
    days = {}
    for offset in range(40):
        date = TODAY - dt.timedelta(days=offset)
        hours = {
            str(hour): random.randint(8, 55)
            for hour in range(8, 24)
            if random.random() < 0.8
        }
        if hours:
            days[date.isoformat()] = hours
    write(root / ".local/state/screentime.json", json.dumps(days))


def shell_history(root: pathlib.Path) -> None:
    commands = (
        ["git status", "git push", "cargo test", "cargo run", "clear", "ls"]
        + ["git log --oneline", "nvim .", "cargo build", "sudo pacman -Syu"]
        * 20
        + ["opencode", "rg TODO", "hyprctl clients", "omarchy menu"]
        * 6
    )
    random.shuffle(commands)
    write(root / ".bash_history", "\n".join(commands) + "\n")

    xbel = "\n".join(
        f'  <bookmark href="file:///home/demo/Projects/demo-app/src/main.rs" visited="2026-08-{day:02d}T10:00:00Z"/>'
        for day in range(12, 20)
    )
    write(root / ".local/share/recently-used.xbel", f"<xbel>\n{xbel}\n</xbel>\n")


def clipboard(root: pathlib.Path) -> None:
    hosts = [
        "https://github.com/demo/your-omarchy",
        "https://docs.rs/gpui",
        "https://wiki.archlinux.org/title/Hyprland",
        "https://youtube.com/watch?v=demo",
        "https://x.com/demo/status/1",
    ]
    items = []
    for index in range(500):
        if index % 7 == 0:
            items.append({"type": "image", "path": "/tmp/demo.png", "capturedAt": "Sunday 10:00"})
        else:
            items.append(
                {
                    "type": "text",
                    "text": random.choice(hosts) + f"/{index}",
                    "capturedAt": "Sunday 10:00",
                }
            )
    write(root / ".local/state/omarchy/clipboard-history.json", json.dumps(items))


def plugins(root: pathlib.Path) -> None:
    entries = [
        ("io.github.demo.quicknotes", "Quick Notes", "Demo", "2026-08-19"),
        ("io.github.demo.launcher", "Launcher", "Demo", "2026-09-02"),
        ("io.github.demo.powerwatch", "Power Watch", "Demo", "2026-10-11"),
        ("omaland", "Omaland", "Bobby", "2026-08-12"),
        ("omaconnect", "OmaConnect", "Jitendra", "2026-08-15"),
        ("omasot", "Screen Time", "Kamal", "2026-08-15"),
        ("plugin-updates", "Plugin updates", "szalikdev", "2026-08-16"),
    ]
    for folder, name, author, installed in entries:
        path = root / f".config/omarchy/plugins/{folder}/manifest.json"
        write(
            path,
            json.dumps(
                {
                    "schemaVersion": 1,
                    "id": folder,
                    "name": name,
                    "version": "1.0.0",
                    "author": author,
                    "description": f"{name} for Omarchy",
                    "license": "MIT",
                }
            ),
        )
        stamp = dt.datetime.fromisoformat(installed + "T12:00:00+05:30").timestamp()
        os.utime(path, (stamp, stamp))


def agents(root: pathlib.Path) -> None:
    usage = root / ".local/state/omarchy/agents/usage"
    write(
        usage / "opencode.json",
        json.dumps(
            {
                "id": "opencode",
                "name": "OpenCode",
                "activeDays": 34,
                "totalPrompts": 812,
                "totalSessions": 96,
                "modelUsage": {
                    "demo-model-large": {"inputTokens": 2_400_000, "outputTokens": 380_000},
                    "demo-model-small": {"inputTokens": 640_000, "outputTokens": 90_000},
                },
            }
        ),
    )
    write(
        usage / "claude.json",
        json.dumps(
            {
                "id": "claude",
                "name": "Claude Code",
                "activeDays": 6,
                "totalPrompts": 54,
                "totalSessions": 11,
                "modelUsage": {
                    "claude-demo": {"inputTokens": 210_000, "outputTokens": 40_000}
                },
            }
        ),
    )


def git_repos(root: pathlib.Path) -> None:
    write(
        root / ".gitconfig",
        "[user]\n\tname = Demo\n\temail = demo@example.com\n",
    )
    projects = root / "Projects"
    repos = [("demo-app", 96), ("demo-api", 54), ("demo-scripts", 22)]
    for name, commits in repos:
        path = projects / name
        (path / "src").mkdir(parents=True, exist_ok=True)
        (path / "src/main.rs").write_text("fn main() {}\n")
        (path / "src/lib.rs").write_text("pub fn demo() {}\n")
        (path / "README.md").write_text(f"# {name}\n")
        subprocess.run(["git", "init", "-q"], cwd=path, check=True)
        for index in range(commits):
            step = 80.0 / max(commits - 1, 1)
            days_ago = int(90 - index * step)
            date = (TODAY - dt.timedelta(days=days_ago)).isoformat() + "T10:00:00+05:30"
            env = os.environ.copy()
            env.update(
                {
                    "GIT_AUTHOR_NAME": "Demo",
                    "GIT_AUTHOR_EMAIL": "demo@example.com",
                    "GIT_COMMITTER_NAME": "Demo",
                    "GIT_COMMITTER_EMAIL": "demo@example.com",
                    "GIT_AUTHOR_DATE": date,
                    "GIT_COMMITTER_DATE": date,
                }
            )
            subprocess.run(
                ["git", "commit", "-q", "--allow-empty", "-m", f"commit {index}"],
                cwd=path,
                env=env,
                check=True,
            )
    print(f"  git: {sum(commits for _, commits in repos)} authored commits in {len(repos)} repos")


def desktop(root: pathlib.Path) -> None:
    binds = []
    for index, key in enumerate(
        ["RETURN", "Q", "W", "E", "R", "T", "F", "B", "SPACE", "TAB"] * 3
    ):
        binds.append(f"bindd = SUPER, {key}, Demo action {index}, exec, demo-command-{index}")
    write(root / ".config/hypr/bindings.conf", "\n".join(binds) + "\n")

    baseline = pathlib.Path("/usr/share/omarchy-nvim/config/lazy-lock.json")
    plugins = {}
    if baseline.exists():
        plugins = json.loads(baseline.read_text())
    plugins["demo-notes"] = {"commit": "demo", "version": "1.0.0"}
    plugins["demo-theme"] = {"commit": "demo", "version": "1.0.0"}
    write(root / ".config/nvim/lazy-lock.json", json.dumps(plugins, indent=2))

    for index in range(12):
        script = root / f".local/bin/demo-tool-{index}"
        script.parent.mkdir(parents=True, exist_ok=True)
        script.write_text("#!/bin/sh\necho demo\n")
        script.chmod(0o755)

    # Units the user added, plus one font file, so the toolkit counts are not
    # all zeros in the demo screenshots.
    for unit in ["demo-agent.service", "demo-sync.service", "demo-backup.timer"]:
        write(root / f".config/systemd/user/{unit}", "[Unit]\nDescription=Demo\n")
    write(root / ".local/share/fonts/DemoSerif.ttf", "demo")


def main() -> None:
    shutil.rmtree(ROOT, ignore_errors=True)
    ROOT.mkdir(parents=True)
    store(ROOT)
    pacman_log(ROOT)
    screentime(ROOT)
    shell_history(ROOT)
    clipboard(ROOT)
    plugins(ROOT)
    agents(ROOT)
    git_repos(ROOT)
    desktop(ROOT)
    print(f"demo home ready: {ROOT}")
    print("run with: HOME=%s USER=demo ./target/release/your-omarchy" % ROOT)


if __name__ == "__main__":
    main()
