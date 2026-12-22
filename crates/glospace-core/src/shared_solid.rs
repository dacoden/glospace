// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! The shared Solid color, applied the same way by every client: permission,
//! one accepted notice, fresh firmware labels, one report, a settled save.
use crate::{DeviceDescriptor, HardwareOperation};
use glospace_protocol::{
    solid::{SharedSolid, SolidStep},
    GmmkDevice,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Where one Apply is. None of these says anything about stored settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Stage {
    /// Nothing has been sent. The keyboard must be idle first.
    Checking,
    /// Sent once. Waiting for the end marker and the quiet interval.
    Processing,
}

impl Stage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Checking => "Checking that the keyboard is idle. Nothing sent yet",
            Self::Processing => "Keyboard is processing. Keep it connected",
        }
    }
}

pub const COMPLETED: &str = "Applied. Processing finished. Storage is not verified.";

pub const NOTICE_TITLE: &str = "Before your first color change";
pub const NOTICE: [&str; 4] = [
    "Your keyboard has one Solid color. Every profile that uses Solid shows it. Keys with their own color keep it.",
    "The keyboard saves it by rewriting part of its settings. If the cable or power fails during that, stored settings can be lost, including key assignments and macros. GloSpace cannot read or restore them.",
    "This takes about 20 seconds. Leave the cable, Fn, profile and knob controls alone until it finishes.",
    "If the result is unclear, GloSpace pauses access to the keyboard. Keep it connected and follow the steps shown.",
];

/// All must be true before a stop can be released.
pub const HEALTH: [&str; 3] = [
    "This is the same keyboard as before, not a replacement",
    "All its lights went out while it was unplugged",
    "It lights up and types normally now",
];
pub const RECOVERED: &str = "Access is available again. This does not show that your stored settings are intact, so check your profiles, key assignments and lighting. The record of the unclear change is kept.";

/// Before the first step. Says why the power has to go, without promising it.
pub const RECOVERY_REASON: &str = "The last color change may still be pending in the keyboard. Removing its power should clear that, but this cannot be measured. Nothing is sent again.";

pub fn step_text(step: glospace_protocol::recovery::Step) -> &'static str {
    use glospace_protocol::recovery::Step;
    match step {
        Step::Connect => {
            "Connect the keyboard to the same USB port as during the color change. Connect no other one of this model."
        }
        Step::CannotWatch => "GloSpace cannot see the USB devices right now. Nothing counts until it can.",
        Step::LeaveConnected(_) => "Do not unplug it yet. A color change could still be running.",
        Step::Unplug => "Now unplug the keyboard's cable. All its lights must go out.",
        Step::KeepUnplugged(_) => "Keep it unplugged.",
        Step::PlugIn => "Plug it into the same USB port again.",
        Step::Starting => "The keyboard is starting.",
        Step::Returned => "The keyboard is back.",
    }
}

pub fn restart_text(why: glospace_protocol::recovery::Restart) -> &'static str {
    use glospace_protocol::recovery::Restart;
    match why {
        Restart::TooEarly => {
            "It was disconnected too early. If a color change was still running, settings may be lost. The steps start again."
        }
        Restart::TooSoon => "It was connected again too soon. The steps start again.",
        Restart::NotWatched => "GloSpace was interrupted while watching. The steps start again.",
        Restart::Changed => "The connection changed unexpectedly. The steps start again.",
        Restart::PortLost => {
            "The USB hub was disconnected as well. Unplug only the keyboard. The steps start again."
        }
        Restart::PortTaken => {
            "Another device was in the keyboard's USB port. Leave that port empty. The steps start again."
        }
    }
}

/// Raise the number when the notice changes in substance. It is then shown again.
const NOTICE_FILE: &str = "shared-solid-notice-1";

/// Whether this build can apply anything at all.
pub const fn enabled() -> bool {
    glospace_protocol::shared_solid_enabled()
}

/// Shared by the interface, the command line and the executor below, so that
/// no client can offer what another one would refuse.
pub fn permitted(operations: &[HardwareOperation]) -> Result<(), String> {
    if crate::planner::shared_solid(operations)?.is_some() {
        glospace_protocol::require_shared_solid()?;
    } else {
        glospace_protocol::require_manual_configuration()?;
    }
    Ok(())
}

/// Presentation only. The executor classifies the reviewed plan itself.
pub fn is_solid(preset: &crate::presets::Preset, (p, l): (u8, u8)) -> bool {
    crate::presets::preset_plan(preset, p, l)
        .and_then(|plan| plan.into_operations())
        .and_then(|ops| crate::planner::shared_solid(&ops))
        .is_ok_and(|solid| solid.is_some())
}

/// After an unclear change a person must see the lights go out and come back.
/// An entirely dark keyboard could never be released again.
pub const DARK: &str = "Choose a color and brightness that you can see. Zero brightness and very dark colors cannot be applied in this alpha.";
/// Least value of the strongest color channel. An assumption, not a measured
/// limit. Every brightness above zero already has a clear step.
pub(crate) const VISIBLE: u8 = 0x40;

/// Why these operations cannot be applied, if so.
pub fn blocked(operations: &[HardwareOperation]) -> Option<String> {
    let reason = permitted(operations).err()?;
    let dark = reason == DARK && glospace_protocol::shared_solid_enabled();
    Some(if dark {
        reason
    } else {
        NOT_IN_THIS_BUILD.into()
    })
}

/// Short reason beside a disabled Apply.
pub const NOT_IN_THIS_BUILD: &str = if glospace_protocol::shared_solid_enabled() {
    "Only a Solid color can be applied in this alpha."
} else {
    "Local editing only"
};

fn notice_directory() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .map(|home| home.join(".local/state/glospace"))
        .ok_or_else(|| "Missing absolute HOME".into())
}

pub fn notice_accepted() -> bool {
    notice_directory().is_ok_and(|dir| accepted_in(&dir))
}

fn accepted_in(dir: &Path) -> bool {
    fs::symlink_metadata(dir.join(NOTICE_FILE)).is_ok_and(|m| m.is_file())
}

/// Call only after the person has seen [`NOTICE`] and agreed.
pub fn accept_notice() -> Result<(), String> {
    accept_in(&notice_directory()?)
}

fn accept_in(dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .and_then(|_| {
            fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .mode(0o600)
                .open(dir.join(NOTICE_FILE))
        })
        .map(drop)
        .map_err(|e| format!("Could not remember your answer: {e}"))
}

pub(crate) fn require_notice() -> Result<(), String> {
    notice_accepted().then_some(()).ok_or_else(|| {
        "Read and accept the notice first: glospace-cli shared-solid-notice".to_owned()
    })
}

pub(crate) fn apply(
    descriptor: &DeviceDescriptor,
    pair: (u8, u8),
    color: SharedSolid,
    progress: &mut dyn FnMut(Stage),
) -> Result<(), String> {
    glospace_protocol::require_shared_solid()?;
    require_notice()?;
    progress(Stage::Checking);
    let device = crate::backend::discovery::open_selected(descriptor)?;
    submit(device, pair, color, progress)
}

/// Takes the handle, so nothing can follow on it.
pub(crate) fn submit(
    mut device: GmmkDevice,
    pair: (u8, u8),
    color: SharedSolid,
    progress: &mut dyn FnMut(Stage),
) -> Result<(), String> {
    require_notice()?;
    let result = device
        .get_firmware_versions()
        .map_err(|e| e.to_string())
        .and_then(|_| {
            device.submit_settled_solid(pair, color, Duration::ZERO, &mut |step| {
                if matches!(step, SolidStep::Sending { .. }) {
                    progress(Stage::Processing);
                }
                Ok(())
            })
        });
    result.map_err(|reason| explain(&reason, device.unresolved()))
}

fn explain(reason: &str, unresolved: bool) -> String {
    if unresolved {
        format!("Result unclear. Do not apply again. {reason}")
    } else {
        format!("Nothing was sent. {reason}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::LightingTarget;

    fn zone(target: LightingTarget) -> HardwareOperation {
        HardwareOperation::SetZoneLighting {
            target,
            red: 0x12,
            green: 0x34,
            blue: 0xff,
            brightness_percent: 40,
        }
    }

    #[test]
    fn permission_follows_the_whole_plan_and_never_one_member() {
        use glospace_protocol::{shared_solid_enabled, MANUAL_CONFIGURATION};
        let solid = zone(LightingTarget::Keybed);
        let single = std::slice::from_ref(&solid);
        assert_eq!(permitted(single).is_ok(), shared_solid_enabled());
        for other in [
            vec![],
            vec![zone(LightingTarget::Side)],
            vec![zone(LightingTarget::Both)],
            vec![solid.clone(), solid.clone()],
            vec![solid.clone(), zone(LightingTarget::Side)],
            vec![HardwareOperation::SetLighting {
                red: 1,
                green: 2,
                blue: 3,
                brightness_percent: 40,
            }],
            vec![HardwareOperation::SetInputLatency { latency_ms: 8 }],
            vec![HardwareOperation::Reset],
            vec![HardwareOperation::CalibrateFull],
        ] {
            assert_eq!(permitted(&other).is_ok(), MANUAL_CONFIGURATION, "{other:?}");
        }
    }

    #[test]
    fn a_dark_solid_is_refused_because_recovery_needs_visible_lights() {
        use glospace_protocol::shared_solid_enabled;
        let solid = |rgb: [u8; 3], brightness_percent| {
            let [red, green, blue] = rgb;
            [HardwareOperation::SetZoneLighting {
                target: LightingTarget::Keybed,
                red,
                green,
                blue,
                brightness_percent,
            }]
        };
        for (rgb, brightness) in [([0; 3], 40), ([255; 3], 0), ([0x3f; 3], 100)] {
            let dark = solid(rgb, brightness);
            assert_eq!(permitted(&dark), Err(DARK.into()));
            let shown = if shared_solid_enabled() {
                DARK
            } else {
                NOT_IN_THIS_BUILD
            };
            assert_eq!(blocked(&dark).as_deref(), Some(shown));
        }
        assert_eq!(
            blocked(&solid([0, 0, 0x40], 5)).is_none(),
            shared_solid_enabled()
        );
    }

    #[test]
    fn the_notice_is_accepted_once_and_needs_a_real_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("state/glospace");
        assert!(!accepted_in(&dir));
        accept_in(&dir).unwrap();
        accept_in(&dir).unwrap();
        assert!(accepted_in(&dir));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_file(dir.join(NOTICE_FILE)).unwrap();
        fs::create_dir(dir.join(NOTICE_FILE)).unwrap();
        assert!(!accepted_in(&dir));
    }

    #[test]
    fn wording_never_claims_storage_and_separates_unsent_from_unclear() {
        assert!(COMPLETED.contains("not verified"));
        for text in [
            Stage::Checking.label(),
            Stage::Processing.label(),
            COMPLETED,
        ] {
            for claim in ["saved", "stored", "verified."] {
                assert!(!text.replace("not verified.", "").contains(claim), "{text}");
            }
        }
        assert!(explain("Why", false).starts_with("Nothing was sent."));
        assert!(explain("Why", true).starts_with("Result unclear."));
    }
}
