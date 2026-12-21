// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
mod brightness;
mod controller;
mod macros;
mod maintenance;
mod messages;
#[cfg(target_os = "linux")]
mod pacing;
mod presets;
mod render;
mod state;
mod synchronization;
mod views;

use messages::{JobEffect, JobFinished, JobTask, JobValue};
pub(crate) use state::GloSpaceApp;
use state::Page;
#[cfg(test)]
mod simulation;
