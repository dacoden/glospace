// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::GloSpaceApp;
use std::time::Duration;
use std::time::Instant;

impl GloSpaceApp {
    pub(super) fn poll_maintenance(&mut self) {
        // The worker can hold this file's revision lock. Keep the pending
        // edit until completion rather than colliding with our own Apply.
        if !self.is_busy()
            && self
                .save_after
                .is_some_and(|deadline| Instant::now() >= deadline)
        {
            self.save_config(None);
        }
        if self
            .monitor_checked
            .is_some_and(|last| last.elapsed() < Duration::from_secs(2))
        {
            return;
        }
        self.monitor_checked = Some(Instant::now());
        if self.foreground_lock.is_none() {
            self.foreground_lock = glospace_core::ProcessLock::acquire("foreground-ui").ok();
        }
        if !self.is_busy() {
            self.refresh_stop();
        }
        self.accept_monitor_status(glospace_core::monitor::MonitorStatus::read().ok().flatten());
    }

    pub(super) fn refresh_pending_inventory(&mut self, context: &eframe::egui::Context) {
        if self.inventory_refresh_pending && !self.is_busy() {
            self.inventory_refresh_pending = false;
            self.start_job(
                context,
                "Updating connected devices",
                super::JobEffect::Discover,
                super::JobTask::Discover,
            );
        }
    }
}
