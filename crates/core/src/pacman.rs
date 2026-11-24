use std::collections::BTreeMap;

use chrono::{DateTime, FixedOffset, NaiveDate};

use crate::paths::Paths;
use crate::text::title_case_package;

/// Packages every Omarchy install pulls in. They say nothing about what the user
/// chose, so they are not a candidate for "your first app".
const BASE_PACKAGES: [&str; 30] = [
    "base",
    "base-devel",
    "linux",
    "linux-firmware",
    "linux-headers",
    "glibc",
    "systemd",
    "sudo",
    "pacman",
    "pacman-mirrorlist",
    "omarchy",
    "omarchy-keyring",
    "omarchy-nvim",
    "yay",
    "paru",
    "git",
    "mesa",
    "hyprland",
    "waybar",
    "pipewire",
    "pipewire-pulse",
    "wireplumber",
    "networkmanager",
    "grub",
    "efibootmgr",
    "foot",
    "alacritty",
    "kitty",
    "zsh",
    "bash",
];

/// What `/var/log/pacman.log` remembers. It is the only file on the machine with
/// a timeline going back to the day the disk was written.
#[derive(Debug, Default, Clone)]
pub struct Pacman {
    /// First line in the log: the base install.
    pub installed_at: Option<DateTime<FixedOffset>>,
    /// First command after the installer's own package sweeps: Omarchy's first boot.
    pub omarchy_at: Option<DateTime<FixedOffset>>,
    /// First thing the user picked themselves, usually an AUR package.
    pub first_app: Option<String>,
    pub first_app_at: Option<DateTime<FixedOffset>>,
    pub installs: usize,
    pub upgrades: usize,
    pub commands: usize,
    /// Unique packages pulled from the AUR through `yay`/`paru`.
    pub aur_packages: Vec<String>,
    /// Installs per calendar day, as recorded in the log's own offset.
    pub per_day: BTreeMap<NaiveDate, usize>,
    pub busiest_day: Option<(NaiveDate, usize)>,
}

/// Parses the active log plus any rotated generations, in the order given by
/// [`Paths::pacman_logs`] (oldest first), so the first timestamp is the real
/// install date rather than the last rotation.
pub fn parse_files(paths: &Paths) -> Pacman {
    let logs: Vec<String> = paths
        .pacman_logs()
        .iter()
        .filter_map(|path| std::fs::read(path).ok())
        .map(|bytes| String::from_utf8_lossy(&bytes).to_string())
        .collect();
    parse_all(logs.iter().map(String::as_str))
}

pub fn parse_all<'a>(logs: impl IntoIterator<Item = &'a str>) -> Pacman {
    let mut out = Pacman::default();
    for log in logs {
        merge(&mut out, parse(log));
    }
    out.busiest_day = out
        .per_day
        .iter()
        .max_by_key(|(_, count)| **count)
        .map(|(day, count)| (*day, *count));
    out
}

fn merge(out: &mut Pacman, part: Pacman) {
    if out.installed_at.is_none() {
        out.installed_at = part.installed_at;
    }
    if out.omarchy_at.is_none() {
        out.omarchy_at = part.omarchy_at;
    }
    if out.first_app.is_none() {
        out.first_app = part.first_app;
        out.first_app_at = part.first_app_at;
    }
    out.installs += part.installs;
    out.upgrades += part.upgrades;
    out.commands += part.commands;
    for (day, count) in part.per_day {
        *out.per_day.entry(day).or_default() += count;
    }
    for package in part.aur_packages {
        if !out.aur_packages.iter().any(|existing| *existing == package) {
            out.aur_packages.push(package);
        }
    }
}

pub fn parse(log: &str) -> Pacman {
    let mut out = Pacman::default();
    // The earliest official-repo install, only used if no AUR package wins.
    let mut first_repo: Option<(String, DateTime<FixedOffset>)> = None;

    for line in log.lines() {
        let Some((at, kind, rest)) = split_line(line) else {
            continue;
        };
        out.installed_at.get_or_insert(at);

        match kind {
            "ALPM" if rest.starts_with("installed ") => {
                out.installs += 1;
                *out.per_day.entry(at.date_naive()).or_default() += 1;
            }
            "ALPM" if rest.starts_with("upgraded ") => {
                out.upgrades += 1;
            }
            "PACMAN" if rest.starts_with("Running '") => {
                out.commands += 1;
                let Some(command) = rest
                    .strip_prefix("Running '")
                    .and_then(|s| s.strip_suffix('\''))
                else {
                    continue;
                };
                if !is_user_command(command) {
                    continue;
                }
                out.omarchy_at.get_or_insert(at);

                let (aur, repo) = packages_from(command);
                if out.first_app.is_none() {
                    if let Some(package) = aur.first() {
                        out.first_app = Some(title_case_package(package));
                        out.first_app_at = Some(at);
                    } else if first_repo.is_none() {
                        if let Some(package) = repo
                            .iter()
                            .map(|p| normalize_package(p))
                            .find(|p| !p.is_empty() && !is_base_package(p))
                        {
                            first_repo = Some((package.to_string(), at));
                        }
                    }
                }
                for package in aur {
                    if !out.aur_packages.iter().any(|p| *p == package) {
                        out.aur_packages.push(package);
                    }
                }
            }
            _ => {}
        }
    }

    // Official-repo installs count too: plenty of people never touch the AUR.
    if out.first_app.is_none() {
        if let Some((package, at)) = first_repo {
            out.first_app = Some(title_case_package(&package));
            out.first_app_at = Some(at);
        }
    }

    out.busiest_day = out
        .per_day
        .iter()
        .max_by_key(|(_, count)| **count)
        .map(|(day, count)| (*day, *count));
    out
}

/// `extra/firefox=128.0-1` -> `firefox`.
fn normalize_package(package: &str) -> &str {
    let package = package.rsplit('/').next().unwrap_or(package);
    package.split(['=', '<', '>']).next().unwrap_or(package)
}

fn is_base_package(package: &str) -> bool {
    BASE_PACKAGES.contains(&package)
}

fn split_line(line: &str) -> Option<(DateTime<FixedOffset>, &str, &str)> {
    let body = line.strip_prefix('[')?;
    let (stamp, rest) = body.split_once("] [")?;
    let at = DateTime::parse_from_str(stamp, "%Y-%m-%dT%H:%M:%S%z").ok()?;
    let (kind, rest) = rest.split_once("] ")?;
    Some((at, kind, rest))
}

/// A command the user (or Omarchy on their behalf) ran, as opposed to the
/// installer's `-b /mnt -r /mnt` chroot sweeps.
fn is_user_command(command: &str) -> bool {
    !command.contains("-b /mnt") && !command.contains("--cachedir=/mnt")
}

fn packages_from(command: &str) -> (Vec<String>, Vec<String>) {
    let words: Vec<&str> = command.split_whitespace().collect();

    // `yay` and `paru` hand pacman a built package: pacman -U .../<pkg>/<pkg>-<ver>...
    if words.iter().any(|w| *w == "-U") {
        let aur = words
            .iter()
            .filter(|w| w.ends_with(".pkg.tar.zst") || w.ends_with(".pkg.tar.xz"))
            .filter_map(|w| package_from_archive(w))
            .collect();
        return (aur, Vec::new());
    }

    if !words.iter().any(|w| *w == "-S") {
        return (Vec::new(), Vec::new());
    }
    let mut repo = Vec::new();
    for (i, word) in words.iter().enumerate() {
        if *word == "-S" {
            for candidate in words.iter().skip(i + 1) {
                if candidate.starts_with('-') {
                    continue;
                }
                repo.push((*candidate).to_string());
            }
            break;
        }
    }
    (Vec::new(), repo)
}

fn package_from_archive(path: &str) -> Option<String> {
    let mut parts = path
        .trim_end_matches(".pkg.tar.zst")
        .trim_end_matches(".pkg.tar.xz")
        .rsplit('/');
    let _file = parts.next()?;
    let dir = parts.next()?;
    // ~/.cache/yay/zen-browser-bin/zen-browser-bin-1.21.10b-1-x86_64.pkg.tar.zst
    Some(dir.to_string()).filter(|d| !d.is_empty() && !d.contains(".cache"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "\
[2026-07-30T23:33:12+0000] [PACMAN] Running 'pacman -b /mnt//var/lib/pacman/ -r /mnt -Sy --noconfirm --needed base sudo'
[2026-07-30T23:33:20+0000] [ALPM] transaction started
[2026-07-30T23:33:20+0000] [ALPM] installed glibc (2.43-2)
[2026-07-30T23:34:01+0000] [PACMAN] Running 'pacman -b /mnt//var/lib/pacman/ -r /mnt -Sy base-devel git omarchy-keyring'
[2026-07-31T05:04:10+0530] [PACMAN] Running 'pacman -S --noconfirm --needed gum'
[2026-07-30T23:43:43+0530] [PACMAN] Running 'pacman -U --needed --noconfirm /home/u/.cache/yay/zen-browser-bin/zen-browser-bin-1.21.10b-1-x86_64.pkg.tar.zst'
[2026-08-01T10:00:00+0530] [ALPM] upgraded hyprland (0.55.0-1 -> 0.56.2-1)
";

    #[test]
    fn reads_the_install_timeline() {
        let log = parse(LOG);
        assert_eq!(
            log.installed_at.unwrap().to_string(),
            "2026-07-30 23:33:12 +00:00"
        );
        assert_eq!(log.installs, 1);
        assert_eq!(log.upgrades, 1);
        assert_eq!(log.commands, 4);
        assert_eq!(log.first_app.as_deref(), Some("Zen Browser"));
        assert_eq!(
            log.omarchy_at.unwrap().to_string(),
            "2026-07-31 05:04:10 +05:30"
        );
        assert_eq!(log.aur_packages, vec!["zen-browser-bin".to_string()]);
    }

    #[test]
    fn ignores_installer_sweeps_for_first_app() {
        let log = parse(
            "[2026-07-30T23:33:12+0000] [PACMAN] Running 'pacman -b /mnt -r /mnt -Sy base sudo'\n",
        );
        assert_eq!(log.first_app, None);
        assert_eq!(log.omarchy_at, None);
    }

    #[test]
    fn install_from_official_repos_counts_as_first_app() {
        let log =
            parse("[2026-07-31T05:04:10+0530] [PACMAN] Running 'pacman -S --noconfirm firefox'\n");
        assert_eq!(log.first_app.as_deref(), Some("Firefox"));
        assert_eq!(
            log.first_app_at.unwrap().to_string(),
            "2026-07-31 05:04:10 +05:30"
        );
    }

    #[test]
    fn base_packages_are_not_first_apps() {
        let log = parse_all([
            "[2026-07-31T05:00:00+0530] [PACMAN] Running 'pacman -S --needed base linux glibc'\n",
            "[2026-07-31T05:04:10+0530] [PACMAN] Running 'pacman -S extra/obsidian=1.8.0-1'\n",
        ]);
        assert_eq!(log.first_app.as_deref(), Some("Obsidian"));
    }

    #[test]
    fn rotated_logs_keep_the_true_install_date() {
        let oldest = "[2026-06-01T09:00:00+0000] [ALPM] installed base (1-1)\n";
        let rotated = "[2026-07-01T10:00:00+0000] [PACMAN] Running 'pacman -S firefox'\n";
        let active = "[2026-08-01T10:00:00+0000] [ALPM] upgraded firefox (1 -> 2)\n";
        let log = parse_all([oldest, rotated, active]);
        assert_eq!(
            log.installed_at.unwrap().to_string(),
            "2026-06-01 09:00:00 +00:00"
        );
        assert_eq!(log.installs, 1);
        assert_eq!(log.upgrades, 1);
        assert_eq!(log.first_app.as_deref(), Some("Firefox"));
    }
}
