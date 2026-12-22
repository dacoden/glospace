// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Synthetic device lists only. Nothing here reads the real USB devices.
use super::*;

const ID: &str = "342d:e3f0:usb-3-6";
const HUB: &str = "/devices/usb3";
const PORT: &str = "/devices/usb3/3-6";

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn usb(node: &str, number: u32, model: bool) -> UsbDevice {
    UsbDevice {
        node: node.into(),
        number,
        model,
    }
}

fn at(identity: &str, generation: &str) -> Endpoint {
    Endpoint {
        device: SupportedDevice {
            instance_id: identity.into(),
            path: "/fixture/hidraw".into(),
            name: "Fixture".into(),
            device_type: "keyboard".into(),
            layout: "ISO".into(),
            vendor_id: VENDOR_ID,
            product_id: PRODUCT_ID,
        },
        generation: generation.into(),
    }
}

/// Drives the watch with one look every 250 ms.
struct Run {
    cycle: PowerCycle,
    now: Duration,
    devices: Vec<UsbDevice>,
    endpoint: Option<Endpoint>,
}

impl Run {
    fn new() -> Self {
        let recorded = Recorded::fixture(ID, Path::new("hid-1"));
        let mut run = Self {
            cycle: PowerCycle::new(recorded),
            now: ms(5_000_000),
            devices: vec![],
            endpoint: None,
        };
        run.plug(7, "hid-1");
        run
    }
    fn plug(&mut self, number: u32, generation: &str) {
        self.devices = vec![usb(HUB, 1, false), usb(PORT, number, true)];
        self.endpoint = Some(at(ID, generation));
    }
    fn unplug(&mut self) {
        self.devices.retain(|d| !d.model);
        self.endpoint = None;
    }
    fn look(&mut self) -> Result<Progress, String> {
        self.look_after(ms(250))
    }
    fn look_after(&mut self, wait: Duration) -> Result<Progress, String> {
        self.now += wait;
        self.cycle.advance(&View {
            began: self.now,
            ended: self.now + ms(5),
            devices: self.devices.clone(),
            endpoint: self.endpoint.clone(),
        })
    }
    /// Look for this long and return the last answer.
    fn watch(&mut self, time: Duration) -> Progress {
        let end = self.now + time;
        loop {
            let progress = self.look().unwrap();
            if self.now >= end {
                return progress;
            }
        }
    }
    fn reach_unplug(&mut self) {
        assert_eq!(self.watch(ms(31_000)).step, Step::Unplug);
    }
    fn reach_plug_in(&mut self) {
        self.reach_unplug();
        self.unplug();
        assert_eq!(self.watch(ms(11_000)).step, Step::PlugIn);
    }
    fn waits_again(&mut self, why: Restart) {
        let p = self.look().unwrap();
        assert_eq!(p.restarted, Some(why));
        let Step::LeaveConnected(left) = p.step else {
            panic!("{p:?}")
        };
        assert!(left > ms(29_000));
        // The full wait applies again and the reason stays visible meanwhile.
        assert_eq!(self.watch(ms(29_000)).restarted, Some(why));
        assert!(matches!(self.look().unwrap().step, Step::LeaveConnected(_)));
        self.reach_unplug();
    }
}

pub(in crate::recovery) fn seen() -> Seen {
    let mut run = Run::new();
    run.reach_plug_in();
    run.plug(8, "hid-2");
    assert_eq!(run.look().unwrap().step, Step::Returned);
    run.cycle.returned().unwrap()
}

#[test]
fn only_the_full_order_returns_the_keyboard() {
    let seen = seen();
    assert_eq!(seen.endpoint.generation, Path::new("hid-2"));
    assert!(seen.absent >= PowerCycle::OFF && seen.same_connection_at_start);

    let mut run = Run::new();
    assert_eq!(
        run.look().unwrap().step,
        Step::LeaveConnected(PowerCycle::UNDISTURBED)
    );
    assert!(matches!(
        run.watch(ms(29_500)).step,
        Step::LeaveConnected(_)
    ));
    run.reach_unplug();
    // Time alone changes nothing at any step.
    assert_eq!(run.watch(ms(600_000)).step, Step::Unplug);
    run.unplug();
    assert!(matches!(
        run.watch(ms(9_500)).step,
        Step::KeepUnplugged(left) if left <= ms(1_000)
    ));
    assert_eq!(run.watch(ms(1_000)).step, Step::PlugIn);
    assert_eq!(run.watch(ms(600_000)).step, Step::PlugIn);
    // Its interface can appear later than the USB device.
    run.plug(8, "hid-2");
    let ready = run.endpoint.take();
    assert_eq!(run.look().unwrap().step, Step::Starting);
    assert!(run.cycle.returned().is_none());
    run.endpoint = ready;
    assert_eq!(run.look().unwrap().step, Step::Returned);
}

#[test]
fn unreadable_device_lists_are_never_an_absence() {
    let mut run = Run::new();
    run.reach_unplug();
    // One failed look is bridged. It adds nothing to any interval.
    run.now += ms(250);
    assert_eq!(run.cycle.unobserved(run.now).step, Step::Unplug);
    assert_eq!(run.look().unwrap().step, Step::Unplug);
    for _ in 0..200 {
        run.now += ms(250);
        let step = run.cycle.unobserved(run.now).step;
        assert!(matches!(step, Step::Unplug | Step::CannotWatch), "{step:?}");
    }
    assert_eq!(run.cycle.unobserved(run.now).step, Step::CannotWatch);
    run.waits_again(Restart::NotWatched);

    // Failure from the first look on.
    let mut run = Run::new();
    assert_eq!(run.cycle.unobserved(run.now).step, Step::CannotWatch);
    assert!(matches!(run.look().unwrap().step, Step::LeaveConnected(_)));
}

#[test]
fn a_missing_interface_is_not_an_absence() {
    let mut run = Run::new();
    run.reach_unplug();
    run.endpoint = None;
    assert_eq!(run.watch(ms(60_000)).step, Step::Unplug);
}

#[test]
fn gaps_restart_every_step() {
    // Suspend, a stopped process and a very slow look are the same here.
    for gap in [ms(1_001), ms(3_600_000)] {
        let mut run = Run::new();
        run.watch(ms(20_000));
        let p = run.look_after(gap).unwrap();
        assert_eq!(p.restarted, Some(Restart::NotWatched));
        run.waits_again(Restart::NotWatched);

        run.look_after(gap).unwrap();
        run.waits_again(Restart::NotWatched);

        // Still absent after the gap. A return in between would be unseen.
        run.unplug();
        run.watch(ms(5_000));
        assert_eq!(run.look_after(gap).unwrap().step, Step::Connect);
        assert_eq!(run.watch(ms(60_000)).step, Step::Connect);
        run.plug(8, "hid-2");
        run.waits_again(Restart::NotWatched);

        // Also when only the return was awaited.
        run.unplug();
        assert_eq!(run.watch(ms(11_000)).step, Step::PlugIn);
        run.plug(9, "hid-3");
        let p = run.look_after(gap).unwrap();
        assert!(matches!(p.step, Step::LeaveConnected(_)));
        assert!(run.cycle.returned().is_none());
    }
    // A slow look alone is a gap as well.
    let mut run = Run::new();
    run.reach_unplug();
    let p = run
        .cycle
        .advance(&View {
            began: run.now + ms(250),
            ended: run.now + ms(1_250),
            devices: vec![usb(HUB, 1, false)],
            endpoint: None,
        })
        .unwrap();
    assert_eq!(
        (p.step, p.restarted),
        (Step::Connect, Some(Restart::NotWatched))
    );
}

#[test]
fn early_or_absent_keyboards_cannot_skip_the_wait() {
    let mut run = Run::new();
    run.watch(ms(29_000));
    run.unplug();
    let p = run.look().unwrap();
    assert_eq!(
        (p.step, p.restarted),
        (Step::Connect, Some(Restart::TooEarly))
    );
    // However long it stays away, this absence does not count.
    assert_eq!(run.watch(ms(600_000)).step, Step::Connect);
    run.plug(8, "hid-2");
    run.waits_again(Restart::TooEarly);

    // A new program knows nothing of an earlier wait or absence.
    let mut run = Run::new();
    run.unplug();
    let p = run.watch(ms(600_000));
    assert_eq!((p.step, p.restarted), (Step::Connect, None));
    run.plug(8, "hid-2");
    assert_eq!(
        run.look().unwrap().step,
        Step::LeaveConnected(PowerCycle::UNDISTURBED)
    );
}

#[test]
fn short_or_unseen_reconnections_start_again() {
    let mut run = Run::new();
    run.reach_unplug();
    run.unplug();
    run.watch(ms(9_000));
    run.plug(8, "hid-2");
    run.waits_again(Restart::TooSoon);
    // Too quick to be seen as an absence.
    run.plug(9, "hid-3");
    run.waits_again(Restart::Changed);
    // The driver was attached again without any removal.
    run.plug(9, "hid-4");
    run.waits_again(Restart::Changed);
    // It left once more before its interface was ready.
    run.unplug();
    assert_eq!(run.watch(ms(11_000)).step, Step::PlugIn);
    run.plug(10, "hid-5");
    run.endpoint = None;
    assert_eq!(run.look().unwrap().step, Step::Starting);
    run.unplug();
    let p = run.look().unwrap();
    assert_eq!(
        (p.step, p.restarted),
        (Step::Connect, Some(Restart::Changed))
    );
}

#[test]
fn an_absence_needs_the_hub_that_reports_the_port() {
    for replaced in [false, true] {
        for off in [ms(0), ms(11_000)] {
            let mut run = Run::new();
            run.reach_unplug();
            run.unplug();
            if !off.is_zero() {
                run.watch(off);
            }
            // Another hub remains, so the list itself is not empty.
            run.devices = vec![usb("/devices/usb1", 1, false)];
            if replaced {
                run.devices.push(usb(HUB, 2, false));
            }
            let p = run.look().unwrap();
            assert_eq!(
                (p.step, p.restarted),
                (Step::Connect, Some(Restart::PortLost))
            );
        }
    }
}

#[test]
fn an_unchanged_connection_is_refused() {
    // The same USB number, the same interface, or the connection on record.
    for (number, generation) in [(7, "hid-2"), (8, "hid-1")] {
        let mut run = Run::new();
        run.reach_plug_in();
        run.plug(number, generation);
        assert_eq!(run.look(), Err(NOT_NEW.into()));
        assert!(run.cycle.returned().is_none());
    }
    // Recovery began on a later connection. Neither that one nor the one on
    // record is a new one.
    for generation in ["hid-1", "hid-2"] {
        let mut run = Run::new();
        run.plug(8, "hid-2");
        run.reach_plug_in();
        run.plug(9, generation);
        assert_eq!(run.look(), Err(NOT_NEW.into()));
    }
}

#[test]
fn other_keyboards_and_ports_are_refused() {
    // From the start.
    let mut run = Run::new();
    run.endpoint = Some(at("342d:e3f0:usb-3-5", "hid-1"));
    assert_eq!(run.look(), Err(OTHER_KEYBOARD.into()));

    // As a replacement, by identity, by port or behind a replaced hub.
    for (devices, identity) in [
        (
            vec![usb(HUB, 1, false), usb(PORT, 8, true)],
            "342d:e3f0:serial",
        ),
        (
            vec![usb(HUB, 1, false), usb("/devices/usb3/3-5", 8, true)],
            ID,
        ),
        (vec![usb(HUB, 2, false), usb(PORT, 8, true)], ID),
    ] {
        let mut run = Run::new();
        run.reach_plug_in();
        run.devices = devices;
        run.endpoint = Some(at(identity, "hid-2"));
        assert_eq!(run.look(), Err(OTHER_KEYBOARD.into()));
    }

    // Two at any time, even while the affected one is unplugged.
    let mut run = Run::new();
    run.devices.push(usb("/devices/usb3/3-5", 8, true));
    assert_eq!(run.look(), Err(AMBIGUOUS.into()));
    let mut run = Run::new();
    run.reach_unplug();
    run.unplug();
    run.watch(ms(5_000));
    run.devices.push(usb("/devices/usb3/3-5", 8, true));
    // One other board while the port is empty counts as a return, too soon.
    // It then fails the check of the recorded port.
    run.endpoint = Some(at("342d:e3f0:usb-3-5", "hid-9"));
    assert_eq!(run.look(), Err(OTHER_KEYBOARD.into()));
}

#[test]
fn the_kernel_list_is_read_completely_or_not_at_all() {
    let tmp = tempfile::tempdir().unwrap();
    let real = tmp.path().join("devices/usb3");
    let list = tmp.path().join("bus");
    let device = |node: &Path, number: &str, vendor: &str, product: &str| {
        fs::create_dir_all(node).unwrap();
        for (name, value) in [
            ("devnum", number),
            ("idVendor", vendor),
            ("idProduct", product),
        ] {
            fs::write(node.join(name), format!("{value}\n")).unwrap();
        }
        let link = list.join(node.file_name().unwrap());
        if !link.exists() {
            std::os::unix::fs::symlink(node, link).unwrap();
        }
    };
    assert!(usb_devices(&list).is_err()); // not available
    fs::create_dir(&list).unwrap();
    assert!(usb_devices(&list).is_err()); // empty
    device(&real, "1", "1d6b", "0002");
    let board = real.join("3-6");
    device(&board, "7", "342d", "e3f0");
    // Interfaces are listed as well and carry no identity.
    fs::create_dir(list.join("3-6:1.2")).unwrap();
    let devices = usb_devices(&list).unwrap();
    assert_eq!(devices.len(), 2);
    let link = connected(&devices).unwrap().unwrap();
    assert_eq!((link.keyboard.number, link.hub.number), (7, 1));

    for (name, value) in [("devnum", "x"), ("idVendor", "")] {
        let good = fs::read(board.join(name)).unwrap();
        fs::write(board.join(name), value).unwrap();
        assert!(usb_devices(&list).is_err());
        fs::remove_file(board.join(name)).unwrap();
        assert!(usb_devices(&list).is_err()); // vanishing while being read
        fs::write(board.join(name), good).unwrap();
    }
    fs::remove_file(list.join("usb3")).unwrap();
    assert!(usb_devices(&list).is_err()); // keyboard without its hub
    device(&real, "1", "1d6b", "0002");
    fs::remove_file(list.join("3-6")).unwrap();
    assert_eq!(connected(&usb_devices(&list).unwrap()), Ok(None));
}

#[test]
fn the_clock_accepts_only_a_plain_uptime() {
    assert_eq!(parse_uptime("12345.67 9.1\n"), Some(ms(12_345_670)));
    for bad in ["", "x 1", "-1 1", "NaN 1", "inf 1"] {
        assert_eq!(parse_uptime(bad), None);
    }
}
