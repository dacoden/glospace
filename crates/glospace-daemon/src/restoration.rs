// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Offline-only rehearsal. The observer has no binding to a writer, no source
//! for these independent measurements and no persistent write permission.
use crate::policy::Policy;
use glospace_core::{
    model::AppConfig,
    planner::{Pair, Planner, Recall},
    DeviceDescriptor, HardwareOperation as Op,
};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Epoch {
    connection: u64,
    config: u64,
    manual: u64,
}

#[derive(Clone, Copy)]
struct Observation<'a> {
    endpoint: &'a DeviceDescriptor,
    epoch: Epoch,
    pair: Pair,
    sample: u64,
    // Independent, fresh base fields in this fixture only. An event or
    // active-pair response alone always has None.
    base: Option<[u8; 7]>,
}

impl Observation<'_> {
    fn valid(&self) -> bool {
        !self.endpoint.id.is_empty()
            && !self.endpoint.path.is_empty()
            && self.endpoint.vendor_id == glospace_protocol::VENDOR_ID
            && self.endpoint.product_id == glospace_protocol::PRODUCT_ID
            && self.endpoint.layout == "ISO"
            && self.pair.0 < 3
            && self.pair.1 < 3
    }
}

// One coordinator per unique endpoint. An ambiguous discovery, resume, lost
// event handle or failed query retires it. Only fresh pair replies reach observe.
struct Coordinator {
    endpoint: DeviceDescriptor,
    epoch: Epoch,
    policy: Policy<Pair>,
    last: u64,
    last_pair: Pair,
    source_base: Option<[u8; 7]>,
    pending: Option<(Pair, Pair)>,
    fault: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Outputs {
    Unknown,
    Held,
    Neutral, // includes pending tap, latch, deep outputs and macro playback
}

/// A single fresh observation under exclusive ownership after native recall.
/// These are fixture inputs, never inferred from a profile reply or GUI receipt.
struct Evidence<'a> {
    observation: Observation<'a>,
    permission: Option<Recall>,
    measured: Option<&'a Op>,
    outputs: Outputs,
    macro_timing_clear: bool,
    exclusive: bool,
    manual_pending: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum ResultState {
    Skipped,
    ProfileRgbMismatchOnly,
    Submitted(Recall),
    Uncertain(Recall),
    Verified(Recall),
}

#[derive(Clone, Copy)]
enum Outcome {
    Interrupted,
    Sent,
    IndependentlyMatched,
}

impl Coordinator {
    fn new(observation: Observation<'_>) -> Option<Self> {
        if !observation.valid() {
            return None;
        }
        let mut policy = Policy::new(false);
        policy.observe(observation.pair);
        Some(Self {
            endpoint: observation.endpoint.clone(),
            epoch: observation.epoch,
            policy,
            last: observation.sample,
            last_pair: observation.pair,
            source_base: None,
            pending: None,
            fault: false,
        })
    }

    fn accepts(&self, obs: Observation<'_>) -> bool {
        !self.fault && obs.valid() && *obs.endpoint == self.endpoint && obs.epoch == self.epoch
    }

    fn observe(&mut self, obs: Observation<'_>) {
        if !self.accepts(obs) {
            self.pending = None;
            self.fault = true;
            return;
        }
        if obs.sample <= self.last {
            return;
        }
        self.last = obs.sample;
        if self.pending.is_some_and(|(_, new)| new != obs.pair) {
            self.pending = None;
            self.source_base = None;
        }
        let previous = self.policy.settled();
        // A superseded or indirect transition loses the RGB comparison.
        // Never reuse a pre-switch sample across intermediate profiles.
        if self.last_pair != obs.pair && previous != Some(self.last_pair) {
            self.source_base = None;
        }
        self.last_pair = obs.pair;
        if self.policy.observe(obs.pair) {
            self.pending = previous.map(|old| (old, obs.pair));
        }
        if self.pending.is_none() && self.policy.settled() == Some(obs.pair) {
            self.source_base = obs.base;
        }
    }

    // Consume first. No follow-up event, config reload, or lock release may
    // cause a retry. The callback receives only a category, never an Op.
    fn assess(
        &mut self,
        committed: &AppConfig,
        path: &Path,
        evidence: Evidence<'_>,
        outcome: impl FnOnce(Recall) -> Outcome,
    ) -> ResultState {
        let Some((old, new)) = self.pending.take() else {
            return ResultState::Skipped;
        };
        let before = self.source_base.take();
        let obs = evidence.observation;
        if !self.accepts(obs)
            || obs.pair != new
            || obs.sample <= self.last
            || !evidence.exclusive
            || evidence.manual_pending
        {
            self.fault = true;
            return ResultState::Skipped;
        }
        self.last = obs.sample;
        let Ok(_revision) = committed.lock_revision(path) else {
            self.fault = true;
            return ResultState::Skipped;
        };
        let Some(category) = Planner::new(committed, &self.endpoint.id, new)
            .ok()
            .and_then(|planner| match (evidence.measured, obs.base) {
                (None, Some(after)) => planner.profile_rgb_mismatch(old, before?, after),
                (operation, None) => planner.recall(old, operation),
                _ => None,
            })
        else {
            return ResultState::Skipped;
        };
        if evidence.permission != Some(category)
            || evidence.outputs != Outputs::Neutral
            || (category == Recall::ProfileRate && !evidence.macro_timing_clear)
        {
            return ResultState::Skipped;
        }
        // The base setter may schedule a 14-block storage pass. Even a
        // qualified RGB contrast cannot establish a safe persistent rewrite.
        // Consume this transition without simulating submission or verification.
        if category == Recall::ProfileRgb {
            return ResultState::ProfileRgbMismatchOnly;
        }
        match outcome(category) {
            Outcome::IndependentlyMatched => ResultState::Verified(category),
            missing => {
                // Even a send receipt cannot establish a fresh baseline.
                self.fault = true;
                if matches!(missing, Outcome::Interrupted) {
                    ResultState::Uncertain(category)
                } else {
                    ResultState::Submitted(category)
                }
            }
        }
    }
}

mod tests {
    use super::*;
    use glospace_core::{
        model::{KeyboardLayout::Iso, LightingTarget},
        presets::{Color, PresetLighting::*},
    };
    const A: Pair = (0, 0);
    const B: Pair = (0, 1);
    const C: Pair = (0, 2);
    const P: Pair = (1, 0);

    fn board() -> DeviceDescriptor {
        DeviceDescriptor {
            id: "board".into(),
            path: "fixture".into(),
            name: "Fixture".into(),
            device_type: "keyboard".into(),
            layout: "ISO".into(),
            vendor_id: 0x342d,
            product_id: 0xe3f0,
        }
    }
    fn obs(d: &DeviceDescriptor, pair: Pair, sample: u64) -> Observation<'_> {
        Observation {
            endpoint: d,
            epoch: Epoch {
                connection: 1,
                config: 5,
                manual: 2,
            },
            pair,
            sample,
            base: None,
        }
    }
    fn transition(d: &DeviceDescriptor, pair: Pair) -> Coordinator {
        let mut state = Coordinator::new(obs(d, A, 1)).unwrap();
        for (i, p) in [(2, A), (3, pair), (4, pair)] {
            state.observe(obs(d, p, i));
        }
        state
    }
    fn evidence<'a>(d: &'a DeviceDescriptor, measured: &'a Op) -> Evidence<'a> {
        Evidence {
            observation: obs(d, B, 5),
            permission: Some(Recall::LayerBase),
            measured: Some(measured),
            outputs: Outputs::Neutral,
            macro_timing_clear: true,
            exclusive: true,
            manual_pending: false,
        }
    }
    fn solid(n: u8) -> Op {
        Op::SetZoneLighting {
            target: LightingTarget::Keybed,
            red: 0,
            green: 203,
            blue: 255,
            brightness_percent: n,
        }
    }
    fn config() -> AppConfig {
        let mut config = AppConfig::default();
        let d = config.ensure_device("board", Iso);
        for (layer, brightness) in [(0, 44), (1, 50), (2, 45)] {
            d.profile_mut().layers[layer].lighting = Some(Zones {
                keybed: Some(Color {
                    rgb: [0, 203, 255],
                    brightness,
                }),
                side: None,
            });
        }
        d.profiles[1].polling_rate_hz = 4000;
        d.profiles[1].polling_selected = true;
        config
    }

    #[test]
    fn rapid_switches_need_distinct_confirmations_and_supersede_a_queued_change() {
        let d = board();
        let mut s = Coordinator::new(obs(&d, A, 1)).unwrap();
        for (n, p) in [(2, A), (3, B), (4, A), (5, C), (6, B), (6, B)] {
            s.observe(obs(&d, p, n));
            assert_eq!(s.pending, None);
        }
        s.observe(obs(&d, B, 7));
        assert_eq!(s.pending, Some((A, B)));
        s.observe(obs(&d, C, 8));
        assert_eq!(s.pending, None);
        s.observe(obs(&d, C, 9));
        assert_eq!(s.pending, Some((B, C)));
        let mut reconnected = Coordinator::new(obs(&d, C, 10)).unwrap();
        reconnected.observe(obs(&d, C, 11));
        assert_eq!(reconnected.pending, None);
    }

    #[test]
    fn independent_observations_only_no_defaults_tables_or_equal_steps() {
        let mut cfg = config();
        let candidate = |c: &AppConfig, p, actual: Option<&Op>| {
            Planner::new(c, "board", p).unwrap().recall(A, actual)
        };
        assert_eq!(candidate(&cfg, B, None), None);
        assert_eq!(candidate(&cfg, B, Some(&solid(50))), None);
        assert_eq!(candidate(&cfg, C, Some(&solid(44))), None);
        assert_eq!(candidate(&cfg, B, Some(&solid(60))), None);
        assert_eq!(
            candidate(&cfg, B, Some(&solid(43))),
            Some(Recall::LayerBase)
        );
        let color = Color {
            rgb: [0; 3],
            brightness: 45,
        };
        for effect in [
            None,
            Some(PerKey {
                keys: Default::default(),
            }),
            Some(Solid {
                color: color.clone(),
            }),
            Some(Zones {
                keybed: None,
                side: Some(color),
            }),
        ] {
            cfg.device_mut("board").unwrap().profile_mut().layers[1].lighting = effect;
            assert_eq!(candidate(&cfg, B, Some(&solid(44))), None);
        }
        let layer = |c: &AppConfig| {
            c.device("board").unwrap().profile().layers[0]
                .lighting
                .clone()
        };
        let retained = layer(&cfg);
        let p = cfg.device_mut("board").unwrap().profile_mut();
        p.layers[0].lighting = Some(Rainbow {
            brightness: 44,
            speed: 45,
        });
        p.layers[1].lighting = Some(Rainbow {
            brightness: 45,
            speed: 45,
        });
        p.layers[1].retained_lighting = retained;
        let actual = Planner::new(&cfg, "board", A)
            .unwrap()
            .saved(glospace_core::presets::PresetKind::Lighting)
            .unwrap()
            .into_manual()
            .unwrap();
        assert_eq!(candidate(&cfg, B, actual.first()), None);
    }

    #[test]
    fn e1_return_quiet_and_context_replies_do_not_supply_lighting_evidence() {
        use glospace_protocol::supervised::{PassiveReport, ProfileSwitch, SwitchDecision};
        use std::time::{Duration, Instant};

        // De-identified host receipt offsets from the return journal. The
        // status pair belongs to the passive guard, never the active filter.
        let origin = Instant::now();
        let at = |us| origin + Duration::from_micros(us);
        let mut guard = ProfileSwitch::at_cue(A, at(765_184));
        for (i, (time, raw)) in [
            (9_568_956, [5, 1, 0, 0]),
            (9_680_564, [5, 15, 1, 0]),
            (9_903_072, [5, 15, 0, 0]),
        ]
        .into_iter()
        .enumerate()
        {
            let frame = PassiveReport::record(
                &mut std::io::sink(),
                Duration::from_micros(time),
                i + 1,
                &raw,
            )
            .unwrap();
            assert!(matches!(
                guard.advance(at(time), Some(frame)),
                SwitchDecision::Wait(_)
            ));
        }
        assert_eq!(guard.advance(at(10_903_650), None), SwitchDecision::Quiet);

        let d = board();
        let mut state = Coordinator::new(obs(&d, P, 751_953)).unwrap();
        state.observe(obs(&d, A, 11_639_951));
        state.observe(obs(&d, A, 12_381_917));
        assert_eq!(state.policy.settled(), Some(A));
        // A single P2 entry reply is not a two-sample source baseline. No
        // cross-session stitching to the interrupted outbound notification.
        assert!(state.pending.is_none() && state.source_base.is_none());
    }

    #[test]
    fn profile_color_is_diagnostic_only_even_with_fresh_contrast_and_permission() {
        let d = board();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config");
        let mut cfg = config();
        let profiles = &mut cfg.device_mut("board").unwrap().profiles;
        profiles[1].layers[0].lighting = Some(Zones {
            keybed: Some(Color {
                rgb: [220, 60, 10],
                brightness: 70,
            }),
            side: None,
        });
        cfg.save(&path).unwrap();
        let before = [7, 10, 9, 9, 0, 203, 255];
        let after = [7, 10, 14, 9, 0, 203, 255];
        for case in [
            "contrast",
            "no baseline",
            "indirect",
            "permission",
            "match",
            "manual",
        ] {
            let mut s = Coordinator::new(obs(&d, A, 1)).unwrap();
            let mut source = obs(&d, A, 2);
            source.base = (case != "no baseline").then_some(before);
            s.observe(source);
            if case == "indirect" {
                s.observe(obs(&d, C, 3));
            }
            s.observe(obs(&d, P, 4));
            s.observe(obs(&d, P, 5));
            let mut observed = obs(&d, P, 6);
            observed.base = Some(if case == "match" {
                [7, 10, 14, 9, 220, 60, 10]
            } else {
                after
            });
            let ev = Evidence {
                observation: observed,
                permission: Some(if case == "permission" {
                    Recall::LayerBase
                } else {
                    Recall::ProfileRgb
                }),
                measured: None,
                outputs: Outputs::Neutral,
                macro_timing_clear: false,
                exclusive: true,
                manual_pending: case == "manual",
            };
            let result = s.assess(&cfg, &path, ev, |_| panic!("profile RGB replay"));
            assert_eq!(
                result,
                if case == "contrast" {
                    ResultState::ProfileRgbMismatchOnly
                } else {
                    ResultState::Skipped
                }
            );
            assert!(s.pending.is_none() && s.source_base.is_none());
            s.observe(obs(&d, P, 7));
            assert!(s.pending.is_none());
        }
    }

    #[test]
    fn stale_identity_config_content_revision_loss_of_lock_or_manual_work_cancels() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config");
        let d = board();
        let mut other = d.clone();
        other.path = "new".into();
        let cfg = config();
        cfg.save(&path).unwrap();
        let measured = solid(45);
        for i in 0..12 {
            let mut s = transition(&d, B);
            let mut ev = evidence(&d, &measured);
            match i {
                0 => ev.observation.endpoint = &other,
                1 => ev.observation.epoch.connection += 1,
                2 => ev.observation.epoch.config += 1,
                3 => ev.observation.epoch.manual += 1,
                4 => ev.observation.pair = C,
                5 => ev.observation.sample = 4,
                6 => ev.exclusive = false,
                7 => ev.manual_pending = true,
                8 => ev.outputs = Outputs::Held,
                9 => ev.outputs = Outputs::Unknown,
                10 => ev.permission = None,
                _ => AppConfig::default().save_if_unchanged(&path, &cfg).unwrap(),
            }
            assert_eq!(
                s.assess(&cfg, &path, ev, |_| panic!("unexpected job")),
                ResultState::Skipped
            );
            assert!(s.pending.is_none());
        }
    }

    #[test]
    fn interruption_and_receipts_are_distinct_and_never_replay() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config");
        let d = board();
        let cfg = config();
        cfg.save(&path).unwrap();
        let measured = solid(44);
        let base = Recall::LayerBase;
        for (outcome, expected) in [
            (Outcome::Interrupted, ResultState::Uncertain(base)),
            (Outcome::Sent, ResultState::Submitted(base)),
            (Outcome::IndependentlyMatched, ResultState::Verified(base)),
        ] {
            let mut s = transition(&d, B);
            assert_eq!(
                s.assess(&cfg, &path, evidence(&d, &measured), |_| outcome),
                expected
            );
            for n in 6..25 {
                s.observe(obs(&d, B, n));
            }
            assert_eq!(
                s.assess(&cfg, &path, evidence(&d, &measured), |_| panic!("retry")),
                ResultState::Skipped
            );
            s.observe(obs(&d, A, 26));
            s.observe(obs(&d, A, 27));
            assert_eq!(
                s.pending.is_some(),
                matches!(outcome, Outcome::IndependentlyMatched)
            );
        }
    }

    #[test]
    fn allowed_rate_still_requires_explicit_intent_and_macro_clearance() {
        let d = board();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config");
        let mut cfg = config();
        let rate = Op::SetPollingRate {
            profile: 1,
            rate_hz: 8000,
        };
        for hz in [125, 250, 500, 1000, 2000, 4000, 8000] {
            cfg.device_mut("board").unwrap().profiles[1].polling_rate_hz = hz;
            assert_eq!(
                Planner::new(&cfg, "board", P)
                    .unwrap()
                    .recall(A, Some(&rate)),
                matches!(hz, 2000 | 4000).then_some(Recall::ProfileRate)
            );
        }
        cfg.device_mut("board").unwrap().profiles[1].polling_rate_hz = 4000;
        cfg.save(&path).unwrap();
        for clear in [true, false] {
            let mut ev = evidence(&d, &rate);
            ev.observation.pair = P;
            ev.permission = Some(Recall::ProfileRate);
            ev.macro_timing_clear = clear;
            assert_eq!(
                transition(&d, P).assess(&cfg, &path, ev, |_| Outcome::IndependentlyMatched),
                if clear {
                    ResultState::Verified(Recall::ProfileRate)
                } else {
                    ResultState::Skipped
                }
            );
        }
        cfg.device_mut("board").unwrap().profiles[1].polling_selected = false;
        assert_eq!(
            Planner::new(&cfg, "board", P)
                .unwrap()
                .recall(A, Some(&rate)),
            None
        );
    }
}
