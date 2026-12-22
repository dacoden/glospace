// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! The one place that decides which reports a build may send. The transport
//! asks here before every mutating report, whatever the caller checked.
use crate::distribution::{MANUAL_CONFIGURATION, SHARED_SOLID};

pub const OBSERVATION_ONLY: &str = if SHARED_SOLID {
    "This alpha can change the shared Solid color only. Other hardware changes are disabled."
} else {
    "This alpha supports observation and local editing only. Hardware changes are disabled."
};

#[derive(Clone, Copy)]
pub(crate) struct Policy {
    manual: bool,
    shared_solid: bool,
}

impl Policy {
    pub(crate) const BUILD: Self = Self {
        manual: MANUAL_CONFIGURATION,
        shared_solid: SHARED_SOLID,
    };

    /// `exact_solid` means that the journal admits one fixed shared Solid
    /// payload, nothing after it, and no completion without a settled save.
    pub(crate) const fn permits(self, exact_solid: bool) -> bool {
        self.manual || (self.shared_solid && exact_solid)
    }
}

pub const fn shared_solid_enabled() -> bool {
    Policy::BUILD.permits(true)
}

pub fn require_manual_configuration() -> Result<(), &'static str> {
    Policy::BUILD
        .permits(false)
        .then_some(())
        .ok_or(OBSERVATION_ONLY)
}

/// Never sufficient alone. The device, labels, active pair, journal and save
/// window are checked separately on the open connection.
pub fn require_shared_solid() -> Result<(), &'static str> {
    shared_solid_enabled().then_some(()).ok_or(OBSERVATION_ONLY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_solid_switch_admits_nothing_but_the_exact_solid() {
        for (manual, shared_solid, other, solid) in [
            (false, false, false, false),
            (false, true, false, true),
            (true, false, true, true),
        ] {
            let policy = Policy {
                manual,
                shared_solid,
            };
            assert_eq!(policy.permits(false), other);
            assert_eq!(policy.permits(true), solid);
        }
        assert_eq!(require_manual_configuration().is_ok(), MANUAL_CONFIGURATION);
        assert_eq!(
            require_shared_solid().is_ok(),
            MANUAL_CONFIGURATION || SHARED_SOLID
        );
    }
}
