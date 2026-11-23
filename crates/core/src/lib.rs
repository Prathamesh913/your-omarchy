//! Read-only collectors for everything Omarchy leaves behind: pacman's log,
//! the plugin directory, screen-time buckets, agent usage and focus intervals.

pub mod agents;
pub mod archetype;
pub mod backfill;
pub mod git;
pub mod icons;
pub mod model;
pub mod pacman;
pub mod paths;
pub mod period;
pub mod plugins;
pub mod screentime;
pub mod shell;
pub mod store;
pub mod summary;
pub mod system;
pub mod text;
pub mod tracked;

pub use agents::{Agent, Agents};
pub use archetype::{Archetype, ArchetypeProfile, Signals};
pub use git::Git;
pub use model::Wrapped;
pub use pacman::Pacman;
pub use paths::Paths;
pub use period::{Kind, Period};
pub use plugins::{Plugin, Plugins};
pub use screentime::Screen;
pub use shell::Shell;
pub use store::{Config, Day, Event, FlowSession, Store};
pub use summary::PeriodSummary;
pub use system::System;
pub use tracked::AppUsage;
