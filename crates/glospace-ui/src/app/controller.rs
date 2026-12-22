// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::state::{Notice, NoticeKind, Scope};
use super::{GloSpaceApp, JobEffect, JobFinished, JobTask, JobValue, Page};
#[cfg(not(test))]
use crate::backend;
use crate::backend::{CliCommand, DeviceDescriptor};
use crate::model::default_config_path;
use crate::model::{AppConfig, KeyboardLayout};
use eframe::egui;
use std::collections::{BTreeMap, BTreeSet};
#[cfg(not(test))]
use std::sync::mpsc;
use std::sync::mpsc::{Receiver, TryRecvError};

impl GloSpaceApp {
    pub(crate) fn new(context: &eframe::CreationContext<'_>) -> Self {
        let config_path = default_config_path();
        let (config, status, can_save) = match AppConfig::load(&config_path) {
            Ok(config) => (config, String::new(), true),
            Err(error) => (AppConfig::default(), error, false),
        };
        let mut app = Self::from_config(config, config_path, status, can_save);
        app.solid_notice_accepted = glospace_core::shared_solid::notice_accepted();
        app.refresh_stop();
        app.foreground_lock = glospace_core::ProcessLock::acquire("foreground-ui").ok();
        app.start_job(
            &context.egui_ctx,
            "Discovering devices",
            JobEffect::Discover,
            JobTask::Discover,
        );
        app
    }

    pub(super) fn from_config(
        config: AppConfig,
        config_path: std::path::PathBuf,
        status: String,
        can_save: bool,
    ) -> Self {
        Self {
            #[cfg(target_os = "linux")]
            pacer: Default::default(),
            #[cfg(test)]
            simulation: Default::default(),
            preset_editor: Default::default(),
            lighting_preset_editor: Default::default(),
            mapping_editor: Default::default(),
            macro_editor: Default::default(),
            saved_config: can_save.then(|| config.clone()),
            save_after: None,
            monitor_checked: None,
            last_monitor_status: None,
            inventory_refresh_pending: false,
            foreground_lock: None,
            config,
            config_path,
            revision: 0,
            devices: Vec::new(),
            selected_device_id: None,
            hardware_profiles: BTreeMap::new(),
            last_hardware_profiles: BTreeMap::new(),
            observation_generations: BTreeMap::new(),
            connection_generations: BTreeMap::new(),
            editing_generation: 0,
            editor_drafts: Default::default(),
            firmware: BTreeMap::new(),
            firmware_updates: BTreeMap::new(),
            firmware_artifacts: BTreeMap::new(),
            firmware_downloads: BTreeMap::new(),
            page: Page::Overview,
            before_settings: Page::Overview,
            sent_rates: BTreeMap::new(),
            receiver: None,
            job_label: None,
            pending_target: None,
            apply_feedback: None,
            last_apply: BTreeMap::new(),
            status,
            save_failed: false,
            notice: None,
            visualization_seconds: 5,
            confirm_reset: false,
            solid_notice_accepted: cfg!(test),
            solid_notice: None,
            solid_stage: None,
            close_requested: false,
            stop: None,
            recovery: None,
        }
    }

    pub(super) fn is_busy(&self) -> bool {
        self.receiver.is_some() || self.recovery.as_ref().is_some_and(|r| r.running())
    }

    pub(super) fn solid_processing(&self) -> bool {
        use glospace_core::shared_solid::Stage;
        self.solid_stage.as_ref().is_some_and(|s| {
            s.load(std::sync::atomic::Ordering::Relaxed) == Stage::Processing as u8
        })
    }

    /// The result of a sent color is still being observed. Closing now would
    /// leave it unclear, so the window closes once the result is known.
    pub(super) fn hold_close(&mut self, context: &egui::Context) {
        if self.solid_stage.is_some() {
            if context.input(|i| i.viewport().close_requested()) {
                self.close_requested = true;
                context.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            use glospace_core::shared_solid::Stage;
            let stage = if self.solid_processing() {
                Stage::Processing
            } else {
                Stage::Checking
            };
            self.job_label = Some(if self.close_requested {
                format!("{}. Closing afterwards", stage.label())
            } else {
                stage.label().into()
            });
        } else if std::mem::take(&mut self.close_requested) && self.stop.is_none() {
            context.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    pub(super) fn selected_descriptor(&self) -> Option<&DeviceDescriptor> {
        let id = self.selected_device_id.as_deref()?;
        self.unique_device(id)
    }

    pub(super) fn unique_device(&self, id: &str) -> Option<&DeviceDescriptor> {
        let mut matches = self.devices.iter().filter(|device| device.id == id);
        let first = matches.next()?;
        (matches.next().is_none()
            && !first.path.is_empty()
            && !self
                .devices
                .iter()
                .any(|d| d.path == first.path && d.id != id))
        .then_some(first)
    }

    fn post(&mut self, scope: Scope, kind: NoticeKind, text: String, seconds: Option<u64>) {
        self.notice = Some(Notice {
            scope,
            kind,
            text,
            until: seconds.map(|s| std::time::Instant::now() + std::time::Duration::from_secs(s)),
        });
    }

    pub(super) fn notify(&mut self, scope: Scope, label: impl Into<String>) {
        self.post(scope, NoticeKind::Info, label.into(), Some(3));
    }

    pub(super) fn notify_saved(&mut self, scope: Scope) {
        self.post(scope, NoticeKind::Saved, "Saved".into(), Some(3));
    }

    /// A result or correction that should wait for the user on its own page.
    pub(super) fn report(&mut self, scope: Scope, text: impl Into<String>) {
        self.post(scope, NoticeKind::Info, text.into(), None);
    }

    /// The live message for one owner, if it is the kind the caller draws.
    pub(super) fn notice_for(
        &mut self,
        ctx: &egui::Context,
        scope: &Scope,
        kind: NoticeKind,
    ) -> Option<String> {
        let now = std::time::Instant::now();
        self.notice
            .take_if(|n| n.until.is_some_and(|until| now >= until));
        let notice = self
            .notice
            .as_ref()
            .filter(|n| &n.scope == scope && n.kind == kind)?;
        if let Some(until) = notice.until {
            ctx.request_repaint_after(until.saturating_duration_since(now));
        }
        Some(notice.text.clone())
    }

    /// `announce` names the editor that asked. Background saves stay silent.
    pub(super) fn save_config(&mut self, announce: Option<Scope>) {
        self.save_after = None;
        let Some(expected) = self.saved_config.as_ref() else {
            self.status = "Saving disabled because the original config could not be loaded".into();
            return;
        };
        if expected == &self.config {
            self.save_failed = false;
            return;
        }
        match self.config.save_if_unchanged(&self.config_path, expected) {
            Ok(()) => {
                self.saved_config = Some(self.config.clone());
                self.save_failed = false;
                if let Some(scope) = announce {
                    self.notify_saved(scope);
                }
            }
            Err(error) => {
                self.save_failed = true;
                self.status = error;
            }
        }
    }

    pub(super) fn record_change(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.save_after = Some(std::time::Instant::now() + std::time::Duration::from_millis(500));
    }

    #[cfg(not(test))]
    pub(super) fn start_job(
        &mut self,
        context: &egui::Context,
        label: impl Into<String>,
        effect: JobEffect,
        task: JobTask,
    ) {
        if self.is_busy() {
            return;
        }
        if matches!(task, JobTask::Preset(..) | JobTask::Commands(..)) {
            self.apply_feedback = None;
        }
        let target = match &task {
            JobTask::Discover => None,
            JobTask::Preset(d, preset, p, l) => Some((
                d,
                Some(format!(
                    "{} · {} · P{} / L{}",
                    preset.kind.label(),
                    preset.name,
                    p + 1,
                    l + 1
                )),
            )),
            JobTask::Commands(d, _) => Some((d, None)),
            JobTask::Refresh(d)
            | JobTask::ReadSelection(d)
            | JobTask::DiscoverFirmware(d)
            | JobTask::DownloadFirmware(d) => Some((d, None)),
        };
        self.pending_target = target.map(|(device, receipt)| super::state::PendingTarget {
            submission: None,
            solid: None,
            id: device.id.clone(),
            path: device.path.clone(),
            connection: self
                .connection_generations
                .get(&device.id)
                .copied()
                .unwrap_or_default(),
            polling: match &task {
                JobTask::Preset(_, preset, p, _) => {
                    preset.polling_rate_hz.map(|hz| (*p as usize, hz))
                }
                _ => None,
            },
            receipt,
        });
        if matches!(task, JobTask::Commands(..) | JobTask::Preset(..)) {
            if let Some(target) = &self.pending_target {
                self.last_apply.remove(&target.id);
                if matches!(task, JobTask::Commands(..)) || target.polling.is_some() {
                    self.sent_rates.retain(|(id, _), _| id != &target.id);
                }
            }
        }
        let (sender, receiver) = mpsc::channel();
        let repaint = context.clone();
        let stage = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(0));
        self.solid_stage = None;
        if let JobTask::Preset(_, preset, p, l) = &task {
            if glospace_core::shared_solid::is_solid(preset, (*p, *l)) {
                self.solid_stage = Some(stage.clone());
            }
        }
        let baseline = matches!(task, JobTask::Preset(..))
            .then(|| (self.config_path.clone(), self.saved_config.clone()));
        std::thread::spawn(move || {
            let lock = || {
                let (path, expected) = baseline.as_ref().ok_or("Missing Apply revision")?;
                let expected = expected.as_ref().ok_or("Configuration unavailable")?;
                Ok::<_, String>((expected.lock_revision(path)?, expected))
            };
            let result = match task {
                JobTask::Discover => backend::discover_devices().map(JobValue::Devices),
                JobTask::Preset(device, preset, profile, layer) => lock()
                    .and_then(|(_guard, config)| {
                        glospace_core::presets::apply_preset(
                            config,
                            &preset,
                            &device,
                            profile,
                            layer,
                            &mut |s| {
                                stage.store(s as u8, std::sync::atomic::Ordering::Relaxed);
                                repaint.request_repaint();
                            },
                        )
                    })
                    .map(JobValue::Message),
                JobTask::ReadSelection(device) => glospace_core::backend::selected_profile(&device)
                    .map(|(profile, layer)| JobValue::Selection(profile, layer)),
                JobTask::Refresh(device) => {
                    backend::refresh_device(&device).map(JobValue::Snapshot)
                }
                JobTask::DiscoverFirmware(device) => {
                    glospace_core::firmware::discover_firmware_artifacts(&device)
                        .map(|report| JobValue::FirmwareDiscovery(device.id, report))
                }
                JobTask::DownloadFirmware(device) => Self::download_firmware_for_research(&device)
                    .map(|receipt| JobValue::FirmwareDownload(device.id, receipt)),
                JobTask::Commands(device, commands) => {
                    backend::run_sequence(&device, &commands).map(JobValue::Message)
                }
            };
            let _ = sender.send(JobFinished { effect, result });
            repaint.request_repaint();
        });
        self.receiver = Some(receiver);
        self.job_label = Some(label.into());
    }

    pub(super) fn poll_job(&mut self, _context: &egui::Context) {
        let finished = match self.receiver.as_ref().map(Receiver::try_recv) {
            Some(Ok(finished)) => finished,
            Some(Err(TryRecvError::Empty)) | None => return,
            Some(Err(TryRecvError::Disconnected)) => JobFinished {
                effect: JobEffect::Tool,
                result: Err("Worker stopped unexpectedly. Check for partial changes.".into()),
            },
        };
        self.receiver = None;
        self.job_label = None;
        if self.solid_stage.take().is_some() {
            self.refresh_stop();
        }
        let JobFinished { effect, result } = finished;

        let sent_settings = self
            .pending_target
            .as_ref()
            .is_some_and(|t| t.receipt.is_some());
        use super::state::ApplyFeedback;
        let applying = self
            .apply_feedback
            .take_if(|f| matches!(f, ApplyFeedback::Applying(_)));
        if let Some(target) = self.pending_target.take() {
            if self
                .connection_generations
                .get(&target.id)
                .copied()
                .unwrap_or_default()
                != target.connection
                || !self
                    .selected_descriptor()
                    .is_some_and(|d| d.id == target.id && d.path == target.path)
            {
                self.status="Connection changed during operation. Result discarded. Check for partial changes.".into();
                return;
            }
            if let Some(label) = target.receipt {
                if !matches!(&result, Ok(JobValue::Message(_))) {
                    let reason = result
                        .as_ref()
                        .err()
                        .map_or("Missing completion", String::as_str);
                    self.status = match (&target.solid, self.stop) {
                        // The banner explains the stop and offers the way out.
                        (Some(_), Some(_)) => "Result unclear. Do not apply again.".into(),
                        (Some(_), None) => reason.into(),
                        _ => "Apply failed. Check for partial changes in Debug.".into(),
                    };
                    self.last_apply.insert(
                        target.id,
                        format!("Failed · {label} · {reason} · Partial changes possible."),
                    );
                    return;
                }
                if let Some((p, hz)) = target.polling {
                    if self
                        .hardware_profiles
                        .get(&target.id)
                        .is_some_and(|active| active.0 == p)
                    {
                        self.sent_rates.insert((target.id.clone(), p), hz);
                    }
                }
                if let Some(submission) = target.submission {
                    if let Err(error) = self.persist_submission(&target.id, submission) {
                        self.save_failed = true;
                        self.status = format!("Sent, but profile settings were not saved. {error}");
                        self.last_apply.insert(target.id, format!("Sent · {label} · Save failed · {error} · Hardware contents unverified"));
                        return;
                    }
                }
                if let Some(scope) = target.solid {
                    let text = glospace_core::shared_solid::COMPLETED.into();
                    self.post(scope, NoticeKind::Info, text, Some(10));
                }
                if let Some(ApplyFeedback::Applying(owner)) = applying {
                    self.apply_feedback = Some(ApplyFeedback::Applied(
                        owner,
                        std::time::Instant::now() + std::time::Duration::from_secs(2),
                    ));
                }
                self.last_apply.insert(
                    target.id,
                    format!("Last sent · {label} · Hardware contents unverified"),
                );
            }
        }
        match result {
            Ok(JobValue::FirmwareDiscovery(id, discovery)) => {
                self.firmware_artifacts.insert(id, discovery);
                self.report(Scope::Page(Page::Firmware), "Official artifacts discovered; revision/authenticity remain unverified. Flashing unavailable.");
            }
            Ok(JobValue::FirmwareDownload(id, receipt)) => {
                self.firmware_downloads.insert(id, receipt);
                self.report(
                    Scope::Page(Page::Firmware),
                    "Downloaded for research only. Nothing extracted, executed, or flashed.",
                );
            }
            Ok(JobValue::Devices(mut devices)) => {
                // Enumeration alone supplies the inventory. Collapse only identical rows.
                let mut seen = BTreeSet::new();
                devices.retain(|d| {
                    seen.insert((
                        d.id.clone(),
                        d.path.clone(),
                        d.vendor_id,
                        d.product_id,
                        d.layout.clone(),
                    ))
                });
                let departed: Vec<_> = self
                    .devices
                    .iter()
                    .filter(|old| {
                        !devices
                            .iter()
                            .any(|new| old.id == new.id && old.path == new.path)
                    })
                    .map(|d| d.id.clone())
                    .collect();
                for id in departed {
                    self.forget_connection(&id);
                }
                for d in &devices {
                    if self
                        .last_monitor_status
                        .as_ref()
                        .is_some_and(|s| s.devices.iter().any(|m| m.id == d.id && m.path != d.path))
                    {
                        self.hardware_profiles.remove(&d.id);
                        self.last_hardware_profiles.remove(&d.id);
                    }
                }
                self.devices = devices;
                if let Some(id) = self.selected_device_id.clone() {
                    if self.unique_device(&id).is_none() {
                        self.forget_connection(&id);
                    }
                }
                self.sync_editors();
            }
            Ok(JobValue::Selection(profile, layer)) => {
                let JobEffect::ReadSelection {
                    device_id,
                    observation_generation,
                    editing_generation,
                } = effect
                else {
                    return;
                };
                // A delayed fallback query must never supersede a daemon observation
                // received since it started, nor undo a later manual selection.
                if self
                    .observation_generations
                    .get(&device_id)
                    .copied()
                    .unwrap_or_default()
                    == observation_generation
                {
                    self.observe_hardware(
                        &device_id,
                        (profile, layer),
                        editing_generation == self.editing_generation,
                    );
                }
            }
            Ok(JobValue::Snapshot(snapshot)) => {
                let JobEffect::Refresh {
                    device_id,
                    connection_generation,
                } = effect
                else {
                    return;
                };
                if self
                    .connection_generations
                    .get(&device_id)
                    .copied()
                    .unwrap_or_default()
                    != connection_generation
                    || !self.devices.iter().any(|d| d.id == device_id)
                {
                    return;
                }
                self.firmware.insert(device_id.clone(), snapshot.firmware);
                self.firmware_updates
                    .insert(device_id.clone(), snapshot.firmware_update);
                // Firmware jobs may include a slow network check; their old profile
                // sample is not a newer hardware selection observation.
                self.notify(
                    Scope::Page(Page::Firmware),
                    "Firmware information refreshed",
                );
            }
            Ok(JobValue::Message(message)) => match effect {
                JobEffect::Tool if sent_settings => {}
                JobEffect::Tool => self.report(Scope::Page(Page::Firmware), message),
                JobEffect::Discover
                | JobEffect::Refresh { .. }
                | JobEffect::ReadSelection { .. } => {}
            },
            Err(error) => self.status = error,
        }
    }

    #[cfg(not(test))]
    fn download_firmware_for_research(device: &DeviceDescriptor) -> Result<String, String> {
        let cache = std::env::var_os("XDG_CACHE_HOME")
            .filter(|value| !value.is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".cache"))
            })
            .ok_or("Cannot locate a user cache directory")?;
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let output = cache
            .join("glospace/firmware")
            .join(format!("GMMK3PROHE75WiredISO-{timestamp}.zip"));
        let receipt = glospace_core::firmware::download_firmware_artifact(
            device,
            glospace_core::firmware::ArtifactKind::Firmware,
            &output,
            None,
        )?;
        Ok(format!(
            "Path: {}\nBytes: {}\nSHA-256: {}\n{}",
            receipt.path.display(),
            receipt.bytes,
            receipt.sha256,
            receipt.discovery.warning
        ))
    }

    pub(super) fn select_device(&mut self, context: &egui::Context, id: &str) {
        let Some(device) = self.unique_device(id).cloned() else {
            return;
        };
        let layout = KeyboardLayout::from_label(&device.layout);
        let existed = self.config.device(&device.id).is_some();
        self.config.ensure_device(&device.id, layout);
        self.editing_generation = self.editing_generation.wrapping_add(1);
        self.selected_device_id = Some(device.id.clone());
        self.cancel_consent();
        if self.editor_drafts.visited.insert(id.to_owned()) {
            if let Some(pair) = self.hardware_profiles.get(&device.id).copied() {
                self.select_editing_pair(&device.id, pair);
            }
        }
        self.sync_editors();
        if !existed {
            self.record_change();
        }
        if self.hardware_profiles.contains_key(&device.id) {
            return;
        }
        self.start_job(
            context,
            format!("Reading {}", device.name),
            JobEffect::ReadSelection {
                device_id: device.id.clone(),
                observation_generation: self
                    .observation_generations
                    .get(&device.id)
                    .copied()
                    .unwrap_or_default(),
                editing_generation: self.editing_generation,
            },
            JobTask::ReadSelection(device),
        );
    }

    pub(super) fn start_tool(
        &mut self,
        context: &egui::Context,
        label: &'static str,
        commands: Vec<CliCommand>,
    ) {
        if let Some(device) = self.selected_descriptor().cloned() {
            self.start_job(
                context,
                label,
                JobEffect::Tool,
                JobTask::Commands(device, commands),
            );
        }
    }
}
