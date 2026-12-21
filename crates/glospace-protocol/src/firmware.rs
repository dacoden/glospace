// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use crate::{calculate_checksum, GmmkDevice, GmmkError, REPORT_ID_0};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirmwareVersions {
    pub keyboard: u16,
    pub radio: u16,
    pub led: u16,
}

pub(crate) fn parse_firmware_version_response(
    response: &[u8],
    command: u8,
) -> Result<u16, GmmkError> {
    // hidapi retains report ID 0 at byte 0. CORE's native wrapper strips it,
    // so CORE sees the command and little-endian version at offsets 0 and 1.
    if response.len() < 4 || response[0] != REPORT_ID_0 || response[1] != command {
        return Err(GmmkError::UnexpectedFirmwareResponse);
    }

    Ok(u16::from_le_bytes([response[2], response[3]]))
}

/// Reported labels on one open connection. Even a complete set of echoes
/// cannot identify the PCB, authenticate installed bytes or establish freshness.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VersionEvidence {
    #[default]
    Unobserved,
    Incomplete,
    Inconsistent,
    Earlier,
    SupportPackageMatch,
    Other(FirmwareVersions),
}

impl From<FirmwareVersions> for VersionEvidence {
    fn from(v: FirmwareVersions) -> Self {
        match (v.keyboard, v.radio, v.led) {
            // Zero can echo the request itself. In particular the LED
            // bridge can report a zero word on failure.
            (0, _, _) | (_, 0, _) | (_, _, 0) => Self::Incomplete,
            (0x103, 0x100, 0x100) => Self::Earlier,
            (0x103, 0x200, 0x101) => Self::SupportPackageMatch,
            _ => Self::Other(v),
        }
    }
}

/// Owned by the same handle as the generation check and exclusive lease.
/// Never reconstruct this state from the version string in a UI snapshot.
#[derive(Default)]
pub(crate) struct SessionVersions {
    evidence: std::cell::Cell<VersionEvidence>,
}

impl SessionVersions {
    fn read(
        &self,
        mut exchange: impl FnMut(&[u8; 64]) -> Result<Vec<u8>, GmmkError>,
    ) -> Result<FirmwareVersions, GmmkError> {
        // A failed refresh invalidates prior evidence even on the first failure.
        // An interrupted or contradictory sequence cannot rehabilitate itself.
        let prior = self.evidence.get();
        if prior != VersionEvidence::Inconsistent {
            self.evidence.set(VersionEvidence::Incomplete);
        }
        let mut complete = true;
        let mut versions = [0; 3];
        for (index, command) in [0xf0, 0x80, 0xae].into_iter().enumerate() {
            let mut payload = [0; 64];
            payload[0] = command;
            payload[7] = calculate_checksum(&payload[..7]);
            let response = exchange(&payload)?;
            // Preserve legacy display decoding of a compact echo. Qualification
            // evidence requires the entire expected HID frame for all three.
            complete &= response.len() == 65;
            versions[index] = parse_firmware_version_response(&response, command)?;
        }
        let versions = FirmwareVersions {
            keyboard: versions[0],
            radio: versions[1],
            led: versions[2],
        };
        let observed = VersionEvidence::from(versions);
        if complete && prior != VersionEvidence::Incomplete {
            self.evidence.set(
                if prior == VersionEvidence::Unobserved || prior == observed {
                    observed
                } else {
                    VersionEvidence::Inconsistent
                },
            );
        }
        Ok(versions)
    }
}

impl GmmkDevice {
    /// Existing three feature exchanges, with no retries or additional probes.
    pub fn get_firmware_versions(&self) -> Result<FirmwareVersions, GmmkError> {
        self.versions.read(|payload| {
            self.send_query(payload)?;
            self.read_feature(65)
        })
    }

    /// Does not query HID. A replacement path or a quarantine invalidates the handle.
    pub fn version_evidence(&self) -> Result<VersionEvidence, GmmkError> {
        self.check_connection()?;
        Ok(self.versions.evidence.get())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use VersionEvidence::*;

    fn replies(
        session: &SessionVersions,
        versions: [u16; 3],
        mut change: impl FnMut(usize, &mut Vec<u8>),
    ) -> Result<FirmwareVersions, GmmkError> {
        let mut i = 0;
        session.read(|p| {
            assert_eq!(p[0], [0xf0, 0x80, 0xae][i]);
            assert_eq!(p[7], calculate_checksum(&p[..7]));
            assert!(p[1..7].iter().chain(&p[8..]).all(|b| *b == 0));
            let mut r = vec![0; 65];
            r[1] = p[0];
            r[2..4].copy_from_slice(&versions[i].to_le_bytes());
            change(i, &mut r);
            i += 1;
            Ok(r)
        })
    }

    const PACKAGE_LABELS: [u16; 3] = [0x103, 0x200, 0x101];

    #[test]
    fn only_a_complete_consistent_session_can_match() {
        let s = SessionVersions::default();
        assert_eq!(s.evidence.get(), Unobserved);
        replies(&s, [0x103, 0x100, 0x100], |_, _| {}).unwrap();
        assert_eq!(s.evidence.get(), Earlier);
        for _ in 0..2 {
            replies(&s, PACKAGE_LABELS, |_, _| {}).unwrap();
            assert_eq!(s.evidence.get(), Inconsistent);
        }
        let replacement = SessionVersions::default();
        assert_eq!(replacement.evidence.get(), Unobserved);
        for _ in 0..2 {
            replies(&replacement, PACKAGE_LABELS, |_, _| {}).unwrap();
            assert_eq!(replacement.evidence.get(), SupportPackageMatch);
        }
        for i in 0..3 {
            let s = SessionVersions::default();
            let mut changed = PACKAGE_LABELS;
            changed[i] = 0xffff;
            let v = replies(&s, changed, |_, _| {}).unwrap();
            assert_eq!(s.evidence.get(), Other(v));
        }
    }

    #[test]
    fn zero_version_echoes_are_missing_evidence_even_in_full_frames() {
        for component in 0..3 {
            let session = SessionVersions::default();
            let mut labels = PACKAGE_LABELS;
            labels[component] = 0;
            replies(&session, labels, |_, _| {}).unwrap();
            assert_eq!(session.evidence.get(), Incomplete);
            replies(&session, PACKAGE_LABELS, |_, _| {}).unwrap();
            assert_eq!(session.evidence.get(), Incomplete);
        }
    }

    #[test]
    fn interrupted_echoes_never_reuse_the_previous_observation() {
        for component in 0..3 {
            for failure in 0..4 {
                let s = SessionVersions::default();
                replies(&s, PACKAGE_LABELS, |_, _| {}).unwrap();
                let result = replies(&s, PACKAGE_LABELS, |i, r| {
                    if i == component {
                        match failure {
                            0 => r[0] = 1,
                            1 => r[1] = 0x85,
                            2 => r.truncate(3),
                            _ => r.truncate(4),
                        }
                    }
                });
                assert_eq!(result.is_ok(), failure == 3);
                assert_eq!(s.evidence.get(), Incomplete);
                replies(&s, PACKAGE_LABELS, |_, _| {}).unwrap();
                assert_eq!(s.evidence.get(), Incomplete);
            }
        }
        let s = SessionVersions::default();
        replies(&s, PACKAGE_LABELS, |_, _| {}).unwrap();
        assert!(s.read(|_| Err(GmmkError::InterfaceNotFound)).is_err());
        assert_eq!(s.evidence.get(), Incomplete);
    }
}
