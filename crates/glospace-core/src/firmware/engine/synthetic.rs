// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Project-owned serialized endpoint at the application-message boundary.
//! Dispatch stamps, stable unit identity, boot witnesses and memory readback are fixture instruments.
use super::super::plan::{Identity, ImagePin};
use super::{Component, Dispatch, Evidence, Handle, Image, Mode, Stop, BLOCK};

const IMAGES: [(ImagePin, u16); 3] = [
    (
        ImagePin {
            component: Component::Keyboard,
            bytes: 13_928,
            sha256: "0bf6ef486187165a0f16729ee399537c699845c5310980846a62aa5a7c018172",
        },
        0x0103,
    ),
    (
        ImagePin {
            component: Component::Radio,
            bytes: 129_120,
            sha256: "5b50632398f0d690d2f0e2a8ff65f3c00b7f87b701a7e21b179e49630c958be6",
        },
        0x0200,
    ),
    (
        ImagePin {
            component: Component::Led,
            bytes: 34_272,
            sha256: "10da24b110a343d90e9c4089b5c6abd43bdfb0fec4224ef84662e35aec3d2dbb",
        },
        0x0101,
    ),
];

fn identity() -> Identity {
    Identity {
        product: "project-owned synthetic stock protocol fixture",
        board_revision: Some("fixture board 1"),
        bootloader: Some("fixture loader 1"),
    }
}

/// Independent admission policy for this source-controlled synthetic release.
/// A self-consistent replacement payload plus its own new digest is insufficient.
pub(super) fn check_manifest(board: &Identity, images: &[Image]) -> Result<(), &'static str> {
    if board != &identity() || images.len() != IMAGES.len() {
        return Err("No fixture manifest for this board and component set");
    }
    for (image, &(pin, version)) in images.iter().zip(&IMAGES) {
        if !pin.matches(image.component, image.bytes.len(), &image.expected_sha256)
            || image.expected_version != version
        {
            return Err("Image metadata differs from the pinned fixture manifest");
        }
    }
    Ok(())
}

pub(super) fn package() -> Vec<Image> {
    IMAGES
        .iter()
        .enumerate()
        .map(|(index, &(pin, expected_version))| Image {
            component: pin.component,
            identity: identity(),
            expected_version,
            expected_sha256: pin.sha256.into(),
            bytes: (0..pin.bytes)
                .map(|offset| (offset % 251) as u8 + index as u8 + 1)
                .collect(),
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Fault {
    None,
    UnknownRecoveryRoute,
    RejectPrepare,
    InterruptData,
    LostFinal,
    StaleFinal,
    UnattributedResult,
    LoaderMismatch,
    MissingApplication,
    AmbiguousReturn,
    DifferentUnit,
    ChangedHandle,
    WrongVersion,
    NoReadback,
    CorruptAfterRestart,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Idle,
    Receiving(Component),
    Finalized(Component),
    Running(Component),
}

const ORIGINAL: Handle = Handle {
    unit: 1,
    generation: 1,
    mode: Mode::Application,
};

pub(super) struct MemoryDevice {
    pub(super) identity: Identity,
    handle: Handle,
    fault: (Component, Fault),
    state: State,
    blocks: u16,
    expected_blocks: u16,
    expected_length: Option<usize>,
    sum: u32,
    mismatch: bool,
    destination: [Vec<u8>; 3],
    previous_dispatch: Option<Dispatch>,
}

impl MemoryDevice {
    pub(super) fn new(component: Component, fault: Fault) -> Self {
        Self {
            identity: identity(),
            handle: ORIGINAL,
            fault: (component, fault),
            state: State::Idle,
            blocks: 0,
            expected_blocks: 0,
            expected_length: None,
            sum: 0,
            mismatch: false,
            destination: Default::default(),
            previous_dispatch: None,
        }
    }

    fn inject(&self, c: Component, fault: Fault) -> bool {
        self.fault == (c, fault)
    }

    pub(super) fn selected(&self) -> Handle {
        ORIGINAL
    }

    pub(super) fn discover(&self) -> Vec<Handle> {
        vec![self.handle]
    }

    pub(super) fn check_recovery_route(&self) -> Result<(), Stop> {
        if self.fault.1 == Fault::UnknownRecoveryRoute {
            Err(Stop::RecoveryRouteUnknown)
        } else {
            Ok(())
        }
    }

    pub(super) fn select_route(&mut self, c: Component) -> Vec<Handle> {
        if c == Component::Keyboard {
            self.handle.mode = Mode::KeyboardLoader;
            self.handle.generation += 1;
        }
        self.discover()
    }

    fn check(&self, handle: Handle, state: State) -> Result<(), Stop> {
        if handle != self.handle {
            return Err(Stop::HandleChanged);
        }
        if self.state != state {
            return Err(Stop::Interrupted);
        }
        Ok(())
    }

    pub(super) fn prepare(
        &mut self,
        c: Component,
        request: &Dispatch,
        bytes: &[u8],
    ) -> Result<Evidence<Vec<u8>>, Stop> {
        let predecessor = match c {
            Component::Keyboard => State::Idle,
            Component::Radio => State::Running(Component::Keyboard),
            Component::Led => State::Running(Component::Radio),
        };
        self.check(request.handle, predecessor)?;
        if self.inject(c, Fault::RejectPrepare) {
            return Err(Stop::PreparationRejected);
        }
        let (count, length) = match (c, bytes) {
            (Component::Led, [0x41, lo, hi]) => ([*lo, *hi], None),
            (Component::Keyboard | Component::Radio, [0xba, 0xc0, lo, hi, a, b, d, e]) => (
                [*lo, *hi],
                Some(u32::from_le_bytes([*a, *b, *d, *e]) as usize),
            ),
            _ => return Err(Stop::PreparationRejected),
        };
        self.expected_blocks = u16::from_le_bytes(count);
        if self.expected_blocks == 0
            || length.is_some_and(|n| n.div_ceil(BLOCK) != usize::from(self.expected_blocks))
        {
            return Err(Stop::PreparationRejected);
        }
        self.expected_length = length;
        self.blocks = 0;
        self.sum = 0;
        self.mismatch = false;
        self.state = State::Receiving(c);
        self.previous_dispatch = Some(request.clone());
        // LED uses a modeled serviced prepare and routed readiness, with no GUI ACK to 41.
        let reply = if c == Component::Led {
            Vec::new()
        } else {
            vec![0xab, 0xc0, count[0], count[1]]
        };
        Ok(Evidence::from_dispatch(request, reply))
    }

    pub(super) fn data(&mut self, c: Component, handle: Handle, block: &[u8]) -> Result<(), Stop> {
        self.check(handle, State::Receiving(c))?;
        if self.blocks >= self.expected_blocks
            || block.is_empty()
            || block.len() > BLOCK
            || (self.blocks + 1 < self.expected_blocks && block.len() != BLOCK)
            || (self.inject(c, Fault::InterruptData) && self.blocks == 1)
        {
            return Err(Stop::Interrupted);
        }
        let damage = self.inject(c, Fault::LoaderMismatch) && self.blocks == 0;
        let destination = &mut self.destination[c as usize];
        let offset = destination.len();
        destination.extend_from_slice(block);
        if damage {
            destination[offset] ^= 1;
        }
        self.mismatch |= &destination[offset..] != block;
        self.sum = block
            .iter()
            .fold(self.sum, |sum, b| sum.wrapping_add(u32::from(*b)));
        self.blocks += 1;
        Ok(())
    }

    pub(super) fn finish(
        &mut self,
        c: Component,
        request: &Dispatch,
        bytes: &[u8],
    ) -> Result<Option<Evidence<Vec<u8>>>, Stop> {
        self.check(request.handle, State::Receiving(c))?;
        let length = self.destination[c as usize].len();
        if self.blocks != self.expected_blocks || self.expected_length.is_some_and(|n| n != length)
        {
            return Err(Stop::Interrupted);
        }
        let sum = self.sum.to_le_bytes();
        let reply = match (c, bytes) {
            (Component::Led, [0xc1, a, b, d, e]) => {
                let pass = [*a, *b, *d, *e] == sum && !self.mismatch;
                vec![0xc1, if pass { 0x55 } else { 0xaa }]
            }
            (
                Component::Keyboard | Component::Radio,
                [0xba, 0xc2, lo, hi, a, b, d, e, n0, n1, n2, n3],
            ) => {
                if u16::from_le_bytes([*lo, *hi]) != self.blocks
                    || u32::from_le_bytes([*n0, *n1, *n2, *n3]) as usize != length
                {
                    return Err(Stop::LoaderRejected);
                }
                let width = if c == Component::Keyboard { 3 } else { 4 };
                let pass = [*a, *b, *d, *e][..width] == sum[..width] && !self.mismatch;
                let mut reply = vec![0xab, 0xc2, *lo, *hi, if pass { 0x55 } else { 0xaa }];
                reply.extend_from_slice(&sum[..width]);
                if c == Component::Radio {
                    reply.extend_from_slice(&u32::from(self.mismatch).to_le_bytes());
                }
                reply
            }
            _ => return Err(Stop::LoaderRejected),
        };
        self.state = State::Finalized(c);
        if self.inject(c, Fault::LostFinal) {
            return Ok(None);
        }
        // Identical bytes can belong to a prior dispatch on this same handle. The scope
        // of a producer stamp, not the marker or completion of a GET, distinguishes them.
        let origin = if self.inject(c, Fault::StaleFinal) {
            self.previous_dispatch.take()
        } else if self.inject(c, Fault::UnattributedResult) {
            None
        } else {
            Some(request.clone())
        };
        Ok(Some(Evidence {
            origin,
            value: reply,
        }))
    }

    pub(super) fn recover(
        &mut self,
        c: Component,
        request: &Dispatch,
    ) -> Result<Evidence<Vec<Handle>>, Stop> {
        self.check(request.handle, State::Finalized(c))?;
        if self.inject(c, Fault::MissingApplication) {
            return Err(Stop::ApplicationRecoveryUnknown);
        }
        if c == Component::Keyboard || self.inject(c, Fault::ChangedHandle) {
            self.handle.generation += 1;
        }
        self.handle.mode = Mode::Application;
        if self.inject(c, Fault::DifferentUnit) {
            self.handle.unit += 1;
        }
        let mut candidates = self.discover();
        if self.inject(c, Fault::AmbiguousReturn) {
            candidates.push(Handle {
                unit: 2,
                ..self.handle
            });
        }
        if self.inject(c, Fault::CorruptAfterRestart) {
            self.destination[c as usize][0] ^= 1;
        }
        self.state = State::Running(c);
        Ok(Evidence::from_dispatch(request, candidates))
    }

    pub(super) fn version(&self, c: Component, request: &Dispatch) -> Result<Evidence<u16>, Stop> {
        self.check(request.handle, State::Running(c))?;
        let version = IMAGES[c as usize].1;
        Ok(Evidence::from_dispatch(
            request,
            if self.inject(c, Fault::WrongVersion) {
                0
            } else {
                version
            },
        ))
    }

    pub(super) fn readback(
        &self,
        c: Component,
        request: &Dispatch,
    ) -> Result<Evidence<&[u8]>, Stop> {
        self.check(request.handle, State::Running(c))?;
        if self.inject(c, Fault::NoReadback) {
            return Err(Stop::ReadbackUnavailable);
        }
        Ok(Evidence::from_dispatch(
            request,
            &self.destination[c as usize],
        ))
    }
}
