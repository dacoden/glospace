// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::messages::JobFinished;
use super::synchronization::EditorDrafts;
use crate::backend::{DeviceDescriptor, FirmwareUpdateReport};
use crate::model::AppConfig;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Page {
    Overview,
    Performance,
    Lighting,
    Mapping,
    Macros,
    Firmware,
    Settings,
}

impl Page {
    pub(super) const DEVICE_PAGES: [(Self, &'static str); 6] = [
        (Self::Overview, "Overview"),
        (Self::Performance, "Performance"),
        (Self::Lighting, "Lighting"),
        (Self::Mapping, "Key Mapping"),
        (Self::Macros, "Macros"),
        (Self::Firmware, "Firmware"),
    ];
}

/// The editor or page a short message belongs to. It is drawn nowhere else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Scope {
    Page(Page),
    Preset(glospace_core::presets::PresetKind, String),
    Profile(
        glospace_core::presets::PresetKind,
        super::synchronization::EditorContext,
    ),
    Macro(glospace_core::macros::MacroId),
}

/// `Saved` only means the local file was written. It never describes the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NoticeKind {
    Saved,
    Info,
}

/// Held in memory only, so nothing reappears after a restart.
#[derive(Debug)]
pub(super) struct Notice {
    pub scope: Scope,
    pub kind: NoticeKind,
    pub text: String,
    /// None stays until it is replaced or dismissed.
    pub until: Option<std::time::Instant>,
}

// This presentation token never authorizes a hardware operation. The worker
// separately checks device identity, transaction ownership and the active pair.
#[derive(Clone, Copy)]
pub(super) enum ApplyFeedback {
    Applying(eframe::egui::Id),
    Applied(eframe::egui::Id, std::time::Instant),
}

pub(super) struct Submission {
    pub profile: usize,
    pub layer: usize,
    pub preset: glospace_core::presets::Preset,
    pub from_profile: bool,
}

pub(super) struct PendingTarget {
    pub submission: Option<Submission>,
    pub id: String,
    pub path: String,
    pub connection: u64,
    pub polling: Option<(usize, u32)>,
    /// Set for one shared Solid: the editor that shows its result.
    pub solid: Option<Scope>,
    pub receipt: Option<String>,
}
pub(crate) struct GloSpaceApp {
    #[cfg(test)]
    pub(super) simulation: super::simulation::Simulation,
    #[cfg(target_os = "linux")]
    pub(super) pacer: super::pacing::Pacer,
    pub(super) apply_feedback: Option<ApplyFeedback>,
    pub(super) pending_target: Option<PendingTarget>,
    pub(super) sent_rates: BTreeMap<(String, usize), u32>,
    pub(super) last_apply: BTreeMap<String, String>,
    pub(super) preset_editor: super::presets::Editor,
    pub(super) macro_editor: super::macros::Editor,
    pub(super) mapping_editor: super::presets::Editor,
    pub(super) lighting_preset_editor: super::presets::Editor,
    pub(super) saved_config: Option<AppConfig>,
    pub(super) save_after: Option<std::time::Instant>,
    pub(super) monitor_checked: Option<std::time::Instant>,
    pub(super) last_monitor_status: Option<glospace_core::monitor::MonitorStatus>,
    pub(super) inventory_refresh_pending: bool,
    pub(super) foreground_lock: Option<glospace_core::ProcessLock>,
    pub(super) config: AppConfig,
    pub(super) config_path: PathBuf,
    pub(super) revision: u64,
    pub(super) devices: Vec<DeviceDescriptor>,
    pub(super) selected_device_id: Option<String>,
    pub(super) hardware_profiles: BTreeMap<String, (usize, usize)>,
    // Retain the last confirmed pair across transient busy/unknown observations.
    pub(super) last_hardware_profiles: BTreeMap<String, (usize, usize)>,
    pub(super) observation_generations: BTreeMap<String, u64>,
    pub(super) connection_generations: BTreeMap<String, u64>,
    pub(super) editing_generation: u64,
    pub(super) editor_drafts: EditorDrafts,
    pub(super) firmware: BTreeMap<String, String>,
    pub(super) firmware_updates: BTreeMap<String, FirmwareUpdateReport>,
    pub(super) firmware_artifacts: BTreeMap<String, glospace_core::firmware::FirmwareDiscovery>,
    pub(super) firmware_downloads: BTreeMap<String, String>,
    pub(super) page: Page,
    pub(super) before_settings: Page,
    pub(super) receiver: Option<Receiver<JobFinished>>,
    pub(super) job_label: Option<String>,
    pub(super) status: String,
    pub(super) save_failed: bool,
    pub(super) notice: Option<Notice>,
    pub(super) visualization_seconds: u64,
    pub(super) confirm_reset: bool,
    /// Loaded once. Nothing here grants access, the executor checks again.
    pub(super) solid_notice_accepted: bool,
    pub(super) solid_notice: Option<eframe::egui::Id>,
    /// Present while one shared Solid is running.
    pub(super) solid_stage: Option<std::sync::Arc<std::sync::atomic::AtomicU8>>,
    pub(super) close_requested: bool,
    pub(super) stop: Option<glospace_core::Stop>,
    pub(super) recovery: Option<super::recovery::Recovery>,
}
