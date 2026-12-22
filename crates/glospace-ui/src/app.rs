// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
mod artwork;
mod brightness;
mod controller;
mod macros;
mod maintenance;
mod messages;
#[cfg(target_os = "linux")]
mod pacing;
mod presets;
mod recovery;
mod render;
mod state;
mod synchronization;
mod theme;
mod views;

use messages::{JobEffect, JobFinished, JobTask, JobValue};
pub(crate) use state::GloSpaceApp;
use state::Page;
pub(crate) use theme::BOARD;
#[cfg(test)]
mod hover_tests;
#[cfg(test)]
mod simulation;
#[cfg(test)]
mod snapshots;
