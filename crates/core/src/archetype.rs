//! The personality engine. Six ways an Omarchy install can go, decided by the
//! things the machine already knows about itself: binds, themes, screen hours,
//! package churn, focus, agents and shell habits.
//!
//! Everything here is deterministic. The same numbers always produce the same
//! archetype, which matters because the share cards and the deck must agree.

use crate::model::Wrapped;
use crate::summary::PeriodSummary;
use crate::text::thousands;

/// Every signal the archetype engine reads. Fields are `Option` when a period
/// deck cannot see them: a week has no all-time package count or keybind file.
#[derive(Debug, Clone, Default)]
pub struct Signals {
    pub binds: Option<u64>,
    /// Wallpaper/theme directories in the current Omarchy theme.
    pub themes: Option<u64>,
    pub packages: Option<u64>,
    pub night_share: f32,
    pub commits: u64,
    pub installs: u64,
    pub upgrades: u64,
    pub aur: u64,
    /// Share of total focus time held by the single most-used app.
    pub top_focus_share: f32,
    pub top_app: Option<String>,
    pub agent_tokens: u64,
    pub active_agents: usize,
    /// Share of focus time spent in a terminal emulator.
    pub terminal_share: f32,
    pub game_seconds: u64,
    pub shell_commands: u64,
    pub focus_seconds: u64,
    pub screen_minutes: u64,
    pub days: u64,
}

impl Signals {
    pub fn from_wrapped(wrapped: &Wrapped) -> Self {
        let focus_total: u64 = wrapped.apps.iter().map(|usage| usage.seconds).sum();
        let terminal_seconds: u64 = wrapped
            .apps
            .iter()
            .filter(|usage| is_terminal(&usage.app))
            .map(|usage| usage.seconds)
            .sum();
        let game_seconds: u64 = wrapped
            .apps
            .iter()
            .filter(|usage| is_game(&usage.app))
            .map(|usage| usage.seconds)
            .sum();
        let top_focus_share = if focus_total == 0 {
            0.0
        } else {
            wrapped
                .apps
                .first()
                .map(|usage| usage.seconds as f32 / focus_total as f32)
                .unwrap_or(0.0)
        };

        Self {
            binds: Some(wrapped.system.binds as u64),
            themes: Some(wrapped.system.wallpapers.len() as u64),
            packages: wrapped.system.packages.map(|count| count as u64),
            night_share: wrapped.screen.night_share,
            commits: wrapped.git.commits as u64,
            installs: wrapped.pacman.installs as u64,
            upgrades: wrapped.pacman.upgrades as u64,
            aur: wrapped.pacman.aur_packages.len() as u64,
            top_focus_share,
            top_app: wrapped.apps.first().map(|usage| usage.app.clone()),
            agent_tokens: wrapped.agents.total_tokens(),
            active_agents: wrapped.agents.active_agents(),
            terminal_share: if focus_total == 0 {
                0.0
            } else {
                terminal_seconds as f32 / focus_total as f32
            },
            game_seconds,
            shell_commands: wrapped.shell.commands as u64,
            focus_seconds: focus_total,
            screen_minutes: wrapped.screen.total_minutes as u64,
            days: wrapped.days_since_install().unwrap_or(0).max(0) as u64,
        }
    }

    pub fn from_summary(summary: &PeriodSummary) -> Self {
        let top_focus_share = if summary.focus_total == 0 {
            0.0
        } else {
            summary
                .focus
                .first()
                .map(|(_, seconds)| *seconds as f32 / summary.focus_total as f32)
                .unwrap_or(0.0)
        };
        let night_minutes: u64 = (22u8..24)
            .chain(0..5)
            .map(|hour| summary.screen_by_hour[hour as usize] as u64)
            .sum();

        let terminal_seconds: u64 = summary
            .focus
            .iter()
            .filter(|(app, _)| is_terminal(app))
            .map(|(_, seconds)| *seconds)
            .sum();
        let game_seconds: u64 = summary
            .focus
            .iter()
            .filter(|(app, _)| is_game(app))
            .map(|(_, seconds)| *seconds)
            .sum();

        Self {
            binds: None,
            themes: None,
            packages: None,
            night_share: if summary.screen_minutes == 0 {
                0.0
            } else {
                night_minutes as f32 / summary.screen_minutes as f32
            },
            commits: summary.commits as u64,
            installs: summary.installs as u64,
            upgrades: summary.upgrades as u64,
            aur: 0,
            top_focus_share,
            top_app: summary.focus.first().map(|(app, _)| app.clone()),
            agent_tokens: summary.agents.iter().map(|(_, tokens)| *tokens).sum(),
            active_agents: summary.agents.len(),
            terminal_share: if summary.focus_total == 0 {
                0.0
            } else {
                terminal_seconds as f32 / summary.focus_total as f32
            },
            game_seconds,
            shell_commands: 0,
            focus_seconds: summary.focus_total,
            screen_minutes: summary.screen_minutes as u64,
            days: summary.measured_days as u64,
        }
    }
}

fn is_terminal(app: &str) -> bool {
    let app = app.to_lowercase();
    [
        "alacritty",
        "kitty",
        "ghostty",
        "foot",
        "wezterm",
        "konsole",
        "terminal",
        "tmux",
        "term",
    ]
    .iter()
    .any(|needle| app.contains(needle))
}

fn is_game(app: &str) -> bool {
    let app = app.to_lowercase();
    [
        "heroic",
        "gamescope",
        "steam",
        "lutris",
        "wine",
        "proton",
        "bottles",
        "retroarch",
        "ryujinx",
        "ppsspp",
        "dolphin-emu",
    ]
    .iter()
    .any(|needle| app.contains(needle))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Archetype {
    RiceDemon,
    NocturnalArchitect,
    BleedingEdgeCultist,
    DeepFocusMonolith,
    AiSynthesist,
    MinimalistHermit,
    TheGamer,
    TheBuilder,
    TheAutomator,
}

impl Archetype {
    pub const ALL: [Archetype; 9] = [
        Archetype::MinimalistHermit,
        Archetype::RiceDemon,
        Archetype::NocturnalArchitect,
        Archetype::BleedingEdgeCultist,
        Archetype::AiSynthesist,
        Archetype::DeepFocusMonolith,
        Archetype::TheGamer,
        Archetype::TheBuilder,
        Archetype::TheAutomator,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Archetype::RiceDemon => "The Rice Demon",
            Archetype::NocturnalArchitect => "The Nocturnal Architect",
            Archetype::BleedingEdgeCultist => "The Bleeding-Edge Cultist",
            Archetype::DeepFocusMonolith => "The Deep-Focus Monolith",
            Archetype::AiSynthesist => "The AI Synthesist",
            Archetype::MinimalistHermit => "The Minimalist Hermit",
            Archetype::TheGamer => "The Gamer",
            Archetype::TheBuilder => "The Builder",
            Archetype::TheAutomator => "The Automator",
        }
    }

    pub fn badge(self) -> &'static str {
        match self {
            Archetype::RiceDemon => "RICE DEMON",
            Archetype::NocturnalArchitect => "NOCTURNAL ARCHITECT",
            Archetype::BleedingEdgeCultist => "BLEEDING-EDGE CULTIST",
            Archetype::DeepFocusMonolith => "DEEP-FOCUS MONOLITH",
            Archetype::AiSynthesist => "AI SYNTHESIST",
            Archetype::MinimalistHermit => "MINIMALIST HERMIT",
            Archetype::TheGamer => "THE GAMER",
            Archetype::TheBuilder => "THE BUILDER",
            Archetype::TheAutomator => "THE AUTOMATOR",
        }
    }

    pub fn tagline(self) -> &'static str {
        match self {
            Archetype::RiceDemon => "You do not use a desktop. You compose one.",
            Archetype::NocturnalArchitect => "You build when the rest of the city is quiet.",
            Archetype::BleedingEdgeCultist => "You live one commit ahead of stable.",
            Archetype::DeepFocusMonolith => "One window, one task, one deep rabbit hole.",
            Archetype::AiSynthesist => "Your co-pilots do the typing now.",
            Archetype::MinimalistHermit => "Everything you need, and almost nothing else.",
            Archetype::TheGamer => "The game is the system; the system is the game.",
            Archetype::TheBuilder => "You do not configure a machine; you construct one.",
            Archetype::TheAutomator => "If it happened twice, it is now a script.",
        }
    }

    pub fn signature(self) -> &'static str {
        match self {
            Archetype::RiceDemon => {
                "Your desktop is not a workspace. It is a gallery, and you are the curator."
            }
            Archetype::NocturnalArchitect => {
                "The best code is written when the rest of the world is asleep."
            }
            Archetype::BleedingEdgeCultist => "If it is stable, it is already old.",
            Archetype::DeepFocusMonolith => {
                "One window. One task. One terrifyingly deep rabbit hole."
            }
            Archetype::AiSynthesist => {
                "Why type it yourself when you can supervise a machine typing it?"
            }
            Archetype::MinimalistHermit => "Everything installed on purpose. Nothing else.",
            Archetype::TheGamer => "You play hard and your machine plays harder.",
            Archetype::TheBuilder => "Your machine is a workshop, not an appliance.",
            Archetype::TheAutomator => {
                "You have automated so much that you forgot how to do it manually."
            }
        }
    }

    /// Colors come from the Omarchy theme, so each archetype gets a key the
    /// app can look up rather than a hard-coded hex value.
    pub fn accent_key(self) -> &'static str {
        match self {
            Archetype::RiceDemon => "red",
            Archetype::NocturnalArchitect => "cyan",
            Archetype::BleedingEdgeCultist => "orange",
            Archetype::DeepFocusMonolith => "accent",
            Archetype::AiSynthesist => "green",
            Archetype::MinimalistHermit => "yellow",
            Archetype::TheGamer => "green",
            Archetype::TheBuilder => "orange",
            Archetype::TheAutomator => "cyan",
        }
    }

    fn priority(self) -> usize {
        match self {
            Archetype::MinimalistHermit => 0,
            Archetype::RiceDemon => 1,
            Archetype::NocturnalArchitect => 2,
            Archetype::BleedingEdgeCultist => 3,
            Archetype::AiSynthesist => 4,
            Archetype::DeepFocusMonolith => 5,
            Archetype::TheGamer => 6,
            Archetype::TheBuilder => 7,
            Archetype::TheAutomator => 8,
        }
    }

    /// Higher wins. The thresholds from the plan are the `100+` band; weaker
    /// evidence still contributes so a sparse period deck can still answer.
    fn score(self, signals: &Signals) -> f32 {
        let night = signals.night_share.clamp(0.0, 1.0);
        match self {
            Archetype::RiceDemon => {
                let binds = signals.binds.unwrap_or(0) as f32;
                let themes = signals.themes.unwrap_or(0) as f32;
                if binds > 30.0 && themes >= 2.0 {
                    120.0 + binds / 10.0 + themes
                } else if binds > 30.0 {
                    45.0 + binds / 10.0
                } else {
                    binds / 10.0 + themes * 2.0
                }
            }
            Archetype::NocturnalArchitect => {
                if night > 0.4 && signals.commits > 0 {
                    120.0 + night * 40.0 + signals.commits as f32 / 100.0
                } else if night > 0.4 {
                    70.0 + night * 30.0
                } else if signals.commits > 0 {
                    10.0 + night * 25.0
                } else {
                    night * 20.0
                }
            }
            Archetype::BleedingEdgeCultist => {
                let churn = (signals.installs + signals.upgrades) as f32;
                let aur = signals.aur as f32;
                if churn > 2000.0 || aur >= 50.0 {
                    120.0 + churn / 100.0 + aur
                } else {
                    churn / 100.0 + aur * 0.5
                }
            }
            Archetype::DeepFocusMonolith => {
                let share = signals.top_focus_share.clamp(0.0, 1.0);
                if share > 0.6 {
                    120.0 + share * 40.0
                } else {
                    share * 60.0
                }
            }
            Archetype::AiSynthesist => {
                let tokens = signals.agent_tokens as f32;
                let agents = signals.active_agents as f32;
                if signals.agent_tokens > 1_000_000 || signals.active_agents >= 2 {
                    120.0 + tokens / 1_000_000.0 * 10.0 + agents
                } else {
                    tokens / 1_000_000.0 * 40.0 + agents * 5.0
                }
            }
            Archetype::MinimalistHermit => {
                let Some(packages) = signals.packages else {
                    return 0.0;
                };
                let Some(binds) = signals.binds else {
                    return 0.0;
                };
                let shell_heavy = signals.terminal_share > 0.5 || signals.shell_commands >= 2_000;
                if packages < 800 && binds < 12 && shell_heavy {
                    140.0 + (800u64.saturating_sub(packages)) as f32 / 10.0
                } else if packages < 800 && binds < 12 {
                    50.0 + (800u64.saturating_sub(packages)) as f32 / 20.0
                } else {
                    0.0
                }
            }
            Archetype::TheGamer => {
                let focus = signals.focus_seconds.max(1) as f32;
                let game_share = signals.game_seconds as f32 / focus;
                if game_share > 0.2 {
                    120.0 + game_share * 60.0
                } else {
                    game_share * 40.0
                }
            }
            Archetype::TheBuilder => {
                let commits = signals.commits as f32;
                if commits >= 100.0 {
                    120.0 + commits / 10.0
                } else {
                    commits
                }
            }
            Archetype::TheAutomator => {
                let shell = signals.shell_commands as f32;
                if shell >= 1000.0 {
                    120.0 + shell / 100.0
                } else {
                    shell / 100.0
                }
            }
        }
    }

    /// Exactly three bullets, each anchored to a real number when there is one.
    fn explain(self, signals: &Signals) -> Vec<String> {
        match self {
            Archetype::RiceDemon => vec![
                match signals.binds {
                    Some(binds) => format!(
                        "{binds} keybinds. Most people stop at ten; you kept going."
                    ),
                    None => "You have more keybinds than most people have keys.".into(),
                },
                match signals.themes {
                    Some(themes) if themes > 0 => format!(
                        "{themes} wallpapers in rotation, because one desktop is a lifestyle choice and forty is a personality."
                    ),
                    _ => "Your wallpaper rotation changes more often than some people change jobs."
                        .into(),
                },
                "Your config is less a setup than a continuously deployed art project.".into(),
            ],
            Archetype::NocturnalArchitect => vec![
                format!(
                    "{:.0}% of your screen time lands after 10pm.",
                    signals.night_share * 100.0
                ),
                match signals.commits {
                    0 => "The commits are few, but the ideas arrive at 2am anyway.".into(),
                    commits => format!(
                        "{commits} commits, a healthy share of them written after midnight."
                    ),
                },
                "The sunrise is a feature you have not gotten around to testing.".into(),
            ],
            Archetype::BleedingEdgeCultist => {
                let churn = signals.installs + signals.upgrades;
                vec![
                    format!(
                        "{} packages installed or upgraded. You do not run software; you chase it.",
                        thousands(churn)
                    ),
                    match signals.aur {
                        0 => "The repos are fine, but the AUR is where the interesting things live."
                            .into(),
                        aur => format!(
                            "{aur} packages from the AUR. The stable branch is for other people."
                        ),
                    },
                    "Your system is never finished, only momentarily up to date.".into(),
                ]
            }
            Archetype::DeepFocusMonolith => vec![
                match &signals.top_app {
                    Some(app) => format!(
                        "{} took {:.0}% of your focus time.",
                        crate::text::title_case_package(app),
                        signals.top_focus_share * 100.0
                    ),
                    None => format!(
                        "Your top app took {:.0}% of your focus time.",
                        signals.top_focus_share * 100.0
                    ),
                },
                "One window, one task, and no context switching to speak of.".into(),
                "Monotasking is a superpower when nobody can interrupt you.".into(),
            ],
            Archetype::AiSynthesist => vec![
                format!(
                    "{} tokens processed, incl. cache reads.",
                    crate::text::compact(signals.agent_tokens)
                ),
                match signals.active_agents {
                    0 | 1 => "One agent, used properly, is a whole second brain.".into(),
                    agents => format!(
                        "{agents} agents active. You are not coding alone; you are supervising."
                    ),
                },
                "You prompt, therefore you ship.".into(),
            ],
            Archetype::MinimalistHermit => vec![
                match signals.packages {
                    Some(packages) => format!(
                        "{} packages installed. Everything else was a decision not to install.",
                        thousands(packages)
                    ),
                    None => "Your package list is short by conviction, not by accident.".into(),
                },
                match signals.binds {
                    Some(binds) => format!(
                        "{binds} keybinds. The defaults were fine; you made them yours."
                    ),
                    None => "A handful of keybinds, each one earning its place.".into(),
                },
                match signals.shell_commands {
                    0 => "The terminal is your file manager, IDE and social life.".into(),
                    commands => format!(
                        "{} shell commands. The terminal is your file manager, IDE and social life.",
                        thousands(commands)
                    ),
                },
            ],
            Archetype::TheGamer => vec![
                format!(
                    "{} of focus time went to games.",
                    crate::text::span_seconds(signals.game_seconds)
                ),
                match &signals.top_app {
                    Some(app) => format!(
                        "{} held your attention. The rest of the desktop was just a launcher.",
                        crate::text::title_case_package(app)
                    ),
                    None => "Your games held your attention. The rest of the desktop was just a launcher."
                        .into(),
                },
                "The work-life balance is a work-in-progress.".into(),
            ],
            Archetype::TheBuilder => vec![
                format!(
                    "{} commits across your projects.",
                    thousands(signals.commits)
                ),
                "You do not configure a machine; you construct one.".into(),
                "Every repository is a brick in something bigger.".into(),
            ],
            Archetype::TheAutomator => vec![
                format!(
                    "{} shell commands. The terminal is your control panel.",
                    thousands(signals.shell_commands)
                ),
                "If it happened twice, it is now a script.".into(),
                "You have automated so much that you forgot how to do it manually.".into(),
            ],
        }
    }
}

#[derive(Debug, Clone)]
pub struct ArchetypeProfile {
    pub archetype: Archetype,
    /// Exactly three reasons, in plain language.
    pub criteria: Vec<String>,
    pub signature: String,
}

impl ArchetypeProfile {
    pub fn title(&self) -> &'static str {
        self.archetype.title()
    }

    pub fn badge(&self) -> &'static str {
        self.archetype.badge()
    }

    pub fn tagline(&self) -> &'static str {
        self.archetype.tagline()
    }

    pub fn accent_key(&self) -> &'static str {
        self.archetype.accent_key()
    }
}

pub fn evaluate(signals: &Signals) -> ArchetypeProfile {
    let mut ranked = Archetype::ALL;
    ranked.sort_by(|a, b| {
        b.score(signals)
            .partial_cmp(&a.score(signals))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.priority().cmp(&b.priority()))
    });
    let archetype = ranked[0];

    // A machine provisioned minutes ago has no personality to read yet. Say so
    // plainly instead of pretending the absence of data is a lifestyle.
    let (criteria, signature) = if freshly_provisioned(signals) {
        (
            fresh_criteria(signals),
            "Every wrapped starts with a freshly wiped disk. Yours is still being written."
                .to_string(),
        )
    } else {
        (
            archetype.explain(signals),
            archetype.signature().to_string(),
        )
    };

    ArchetypeProfile {
        archetype,
        criteria,
        signature,
    }
}

/// True when there is genuinely nothing to read: no habits, no focus, no
/// commits and almost no tracked screen time.
fn freshly_provisioned(signals: &Signals) -> bool {
    signals.days < 2
        && signals.focus_seconds < 30 * 60
        && signals.screen_minutes < 30
        && signals.commits == 0
        && signals.agent_tokens == 0
        && signals.shell_commands == 0
        && signals.top_focus_share == 0.0
        && signals.binds.unwrap_or(0) < 12
        && signals.themes.unwrap_or(0) < 2
        && signals.packages.unwrap_or(0) < 800
}

fn fresh_criteria(signals: &Signals) -> Vec<String> {
    let screen = if signals.screen_minutes > 0 {
        format!("{} minutes", signals.screen_minutes)
    } else {
        "no measurable screen time yet".to_string()
    };
    vec![
        "Freshly provisioned: the tracker has not had a full day to fill its first rollup."
            .to_string(),
        format!("So far it has recorded {screen}. The first real patterns need ordinary use."),
        "Come back after a few working days and this readout will have something to argue about."
            .to_string(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_heavy_rice_setup_makes_a_rice_demon() {
        let profile = evaluate(&Signals {
            binds: Some(64),
            themes: Some(9),
            ..Default::default()
        });
        assert_eq!(profile.archetype, Archetype::RiceDemon);
        assert_eq!(profile.criteria.len(), 3);
        assert!(profile.criteria[0].contains("64"));
    }

    #[test]
    fn late_nights_and_commits_make_a_nocturnal_architect() {
        let profile = evaluate(&Signals {
            night_share: 0.58,
            commits: 240,
            ..Default::default()
        });
        assert_eq!(profile.archetype, Archetype::NocturnalArchitect);
        assert!(profile.criteria[0].contains("58%"));
    }

    #[test]
    fn package_churn_makes_a_bleeding_edge_cultist() {
        let profile = evaluate(&Signals {
            installs: 1_600,
            upgrades: 1_200,
            aur: 68,
            ..Default::default()
        });
        assert_eq!(profile.archetype, Archetype::BleedingEdgeCultist);
    }

    #[test]
    fn one_app_above_sixty_percent_makes_a_monolith() {
        let profile = evaluate(&Signals {
            top_focus_share: 0.72,
            top_app: Some("zen".into()),
            ..Default::default()
        });
        assert_eq!(profile.archetype, Archetype::DeepFocusMonolith);
        assert!(profile.criteria[0].contains("72%"));
    }

    #[test]
    fn a_million_tokens_makes_an_ai_synthesist() {
        let profile = evaluate(&Signals {
            agent_tokens: 2_400_000,
            active_agents: 3,
            ..Default::default()
        });
        assert_eq!(profile.archetype, Archetype::AiSynthesist);
    }

    #[test]
    fn a_tiny_install_with_a_terminal_habit_makes_a_hermit() {
        let profile = evaluate(&Signals {
            packages: Some(410),
            binds: Some(4),
            terminal_share: 0.74,
            shell_commands: 3_100,
            ..Default::default()
        });
        assert_eq!(profile.archetype, Archetype::MinimalistHermit);
        assert!(profile.criteria[0].contains("410"));
    }

    #[test]
    fn empty_signals_still_return_three_bullets() {
        let profile = evaluate(&Signals::default());
        assert_eq!(profile.criteria.len(), 3);
        assert!(profile.criteria.iter().all(|line| !line.is_empty()));
    }

    #[test]
    fn a_brand_new_machine_acknowledges_the_fresh_install() {
        let profile = evaluate(&Signals {
            days: 1,
            screen_minutes: 8,
            ..Default::default()
        });
        assert_eq!(profile.criteria.len(), 3);
        assert!(profile.criteria[0].to_lowercase().contains("fresh"));
        assert!(profile.criteria[1].contains("8 minutes"));
        assert!(profile
            .signature
            .to_lowercase()
            .contains("still being written"));
    }

    #[test]
    fn periods_can_score_from_focus_alone() {
        let signals = Signals {
            top_focus_share: 0.81,
            top_app: Some("Alacritty".into()),
            ..Default::default()
        };
        assert_eq!(evaluate(&signals).archetype, Archetype::DeepFocusMonolith);
    }

    #[test]
    fn wrapped_and_summary_signal_constructors_are_stable() {
        let wrapped = Wrapped::default();
        let signals = Signals::from_wrapped(&wrapped);
        assert_eq!(signals.binds, Some(0));
        assert_eq!(signals.top_focus_share, 0.0);

        let summary = PeriodSummary::default();
        let signals = Signals::from_summary(&summary);
        assert_eq!(signals.screen_minutes, 0);
        assert_eq!(signals.night_share, 0.0);
    }

    #[test]
    fn time_in_games_makes_a_gamer() {
        let profile = evaluate(&Signals {
            focus_seconds: 10_000,
            game_seconds: 5_200,
            ..Default::default()
        });
        assert_eq!(profile.archetype, Archetype::TheGamer);
        assert!(profile.criteria[0].contains("1h 26m"));
    }

    #[test]
    fn consistent_commits_make_a_builder() {
        let profile = evaluate(&Signals {
            commits: 620,
            ..Default::default()
        });
        assert_eq!(profile.archetype, Archetype::TheBuilder);
        assert!(profile.criteria[0].contains("620"));
    }

    #[test]
    fn a_shell_heavy_machine_makes_an_automator() {
        let profile = evaluate(&Signals {
            shell_commands: 4_800,
            ..Default::default()
        });
        assert_eq!(profile.archetype, Archetype::TheAutomator);
        assert!(profile.criteria[0].contains("4,800"));
    }

    #[test]
    fn a_period_summary_can_see_games_and_terminals() {
        let summary = PeriodSummary {
            focus: vec![
                ("steam".to_string(), 6_000),
                ("Alacritty".to_string(), 4_000),
            ],
            focus_total: 10_000,
            ..Default::default()
        };
        let signals = Signals::from_summary(&summary);
        assert_eq!(signals.game_seconds, 6_000);
        assert!((signals.terminal_share - 0.4).abs() < 0.001);
        assert_eq!(evaluate(&signals).archetype, Archetype::TheGamer);
    }
}
