// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
//! Synthetic device lists only. Nothing here reads the real USB devices.
use super::*;

const ID: &str = "342d:e3f0:usb-3-6";
const HUB: &str = "/devices/usb3";
const PORT: &str = "/devices/usb3/3-6";
const TWIN: &str = "/devices/usb4/4-2";

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn usb(node: &str, number: u32, model: bool) -> UsbDevice {
    UsbDevice {
        node: node.into(),
        number,
        model,
        twin: model.then(|| TWIN.into()),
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
    fn waits_again_after(&mut self, why: Restart) {
        let p = self.look().unwrap();
        assert_eq!((p.step, p.restarted), (Step::Connect, Some(why)));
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
    // Looked for before the wait, but never during it or the absence.
    assert!(run.cycle.needs_interface());
    run.look().unwrap();
    assert!(!run.cycle.needs_interface());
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
}

#[test]
fn a_slow_or_repeated_start_keeps_the_complete_absence() {
    let mut run = Run::new();
    run.reach_plug_in();
    let whole = run.now;
    run.plug(8, "hid-2");
    run.endpoint = None;
    assert_eq!(run.look().unwrap().step, Step::Starting);
    assert!(run.cycle.needs_interface());
    // Its names can take long to read while it starts.
    assert_eq!(run.look_after(ms(4_000)).unwrap().step, Step::Starting);
    assert_eq!(
        run.cycle.unobserved(run.now + ms(4_000)).step,
        Step::CannotWatch
    );
    // It connects again, seen as gone or only by its new number.
    run.unplug();
    assert_eq!(run.watch(ms(5_000)).step, Step::PlugIn);
    run.plug(9, "hid-3");
    run.endpoint = None;
    assert_eq!(run.look().unwrap().step, Step::Starting);
    run.plug(10, "hid-4");
    assert_eq!(run.look().unwrap().step, Step::Returned);
    let seen = run.cycle.returned().unwrap();
    assert_eq!(seen.endpoint.generation, Path::new("hid-4"));
    assert_eq!((seen.link.keyboard.number, seen.previous_number), (10, 7));
    // Later times without it add nothing.
    assert!(seen.absent >= PowerCycle::OFF && seen.absent <= whole);
    assert!(seen.absent < ms(11_500));

    // The empty port, the hub and the new connection still count.
    for case in 0..4 {
        let mut run = Run::new();
        run.reach_plug_in();
        run.plug(8, "hid-2");
        run.endpoint = None;
        run.look().unwrap();
        run.unplug();
        match case {
            0 => run.devices.push(usb(PORT, 9, false)),
            1 => run.devices = vec![usb("/devices/usb1", 1, false)],
            2 => run.plug(7, "hid-3"),
            _ => run.plug(9, "hid-1"),
        }
        match case {
            0 => run.waits_again_after(Restart::PortTaken),
            1 => run.waits_again_after(Restart::PortLost),
            _ => assert_eq!(run.look(), Err(NOT_NEW.into())),
        }
    }
}

#[test]
fn a_change_at_the_other_port_of_the_socket_is_no_new_connection() {
    let mut run = Run::new();
    run.watch(ms(5_000));
    run.devices.push(usb(TWIN, 8, false));
    assert!(matches!(
        run.look().unwrap(),
        Progress {
            step: Step::LeaveConnected(_),
            restarted: None
        }
    ));
    // Occupied beside the connected keyboard, so it is another socket.
    run.reach_unplug();
    run.unplug();
    assert!(run.devices.iter().any(|d| d.node == Path::new(TWIN)));
    assert_eq!(run.watch(ms(11_000)).step, Step::PlugIn);
    let (one, mut other) = (usb(PORT, 7, true), usb(PORT, 7, true));
    other.twin = None;
    assert_eq!(one, other);
    let link = |twin| {
        let mut keyboard = usb(PORT, 7, true);
        keyboard.twin = twin;
        connected(&[usb(HUB, 1, false), keyboard]).unwrap()
    };
    assert_eq!(link(None), link(Some(TWIN.into())));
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
fn another_device_in_the_socket_is_never_an_empty_port() {
    for node in [PORT, TWIN] {
        // From the first look without the keyboard, during the absence, and
        // when only the return was awaited.
        for off in [None, Some(ms(5_000)), Some(ms(11_000))] {
            let mut run = Run::new();
            run.reach_unplug();
            run.unplug();
            if let Some(off) = off {
                run.watch(off);
            }
            run.devices.push(usb(node, 8, false));
            let p = run.look().unwrap();
            assert_eq!(
                (p.step, p.restarted),
                (Step::Connect, Some(Restart::PortTaken))
            );
            // However long it stays, and also after it left.
            assert_eq!(run.watch(ms(60_000)).step, Step::Connect);
            run.unplug();
            run.devices.retain(|d| d.node != Path::new(node));
            assert_eq!(run.watch(ms(60_000)).step, Step::Connect);
            run.plug(9, "hid-2");
            run.waits_again(Restart::PortTaken);
        }
    }
    // Other sockets do not matter, nor does one that is wrongly called the same.
    for (node, before) in [("/devices/usb3/3-5", false), (TWIN, true)] {
        let mut run = Run::new();
        if before {
            run.devices.push(usb(node, 8, false));
        }
        run.reach_unplug();
        run.unplug();
        if !before {
            run.devices.push(usb(node, 8, false));
        }
        assert_eq!(run.watch(ms(11_000)).step, Step::PlugIn);
    }
}

#[test]
fn both_ports_of_one_socket_are_found() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    for (node, port, peer, twin) in [
        (
            "usb3/3-6",
            "usb3/3-0:1.0/usb3-port6",
            "usb4/4-0:1.0/usb4-port2",
            "usb4/4-2",
        ),
        (
            "usb3/3-1/3-1.2",
            "usb3/3-1/3-1:1.0/3-1-port2",
            "usb4/4-3/4-3:1.0/4-3-port1",
            "usb4/4-3/4-3.1",
        ),
    ] {
        let node = root.join(node);
        for dir in [&node, &root.join(port), &root.join(peer)] {
            fs::create_dir_all(dir).unwrap();
        }
        assert_eq!(super::twin(&node), None);
        std::os::unix::fs::symlink(root.join(peer), root.join(port).join("peer")).unwrap();
        assert_eq!(super::twin(&node), Some(root.join(twin)));
    }
}

#[test]
fn the_device_list_is_complete_or_an_error() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let list = root.join("list");
    fs::create_dir(&list).unwrap();
    assert!(usb_devices(&list).is_err());
    let (vendor, product) = (format!("{VENDOR_ID:04x}"), format!("{PRODUCT_ID:04x}"));
    for (node, id, number) in [
        ("usb3", ("1d6b", "0002"), 1),
        ("usb4", ("1d6b", "0003"), 1),
        ("usb3/3-6", (vendor.as_str(), product.as_str()), 7),
    ] {
        let node = root.join(node);
        fs::create_dir_all(&node).unwrap();
        fs::write(node.join("idVendor"), id.0).unwrap();
        fs::write(node.join("idProduct"), id.1).unwrap();
        fs::write(node.join("devnum"), format!("{number}\n")).unwrap();
        symlink(&node, list.join(node.file_name().unwrap())).unwrap();
    }
    let (port, peer) = ("usb3/3-0:1.0/usb3-port6", "usb4/4-0:1.0/usb4-port2");
    fs::create_dir_all(root.join(port)).unwrap();
    fs::create_dir_all(root.join(peer)).unwrap();
    symlink(root.join(peer), root.join(port).join("peer")).unwrap();
    // The link knows both ports of the socket.
    let link = connected(&usb_devices(&list).unwrap()).unwrap().unwrap();
    assert_eq!(link.twin, Some(root.join("usb4/4-2")));
    assert_eq!((link.keyboard.number, link.hub.number), (7, 1));
    // An entry that leaves while it is read.
    symlink(root.join("gone"), list.join("3-5")).unwrap();
    assert!(usb_devices(&list).is_err());
    fs::remove_file(list.join("3-5")).unwrap();
    for name in ["idVendor", "idProduct", "devnum"] {
        let file = root.join("usb3/3-6").join(name);
        let kept = fs::read(&file).unwrap();
        fs::remove_file(&file).unwrap();
        assert!(usb_devices(&list).is_err(), "{name}");
        fs::write(&file, kept).unwrap();
    }
    fs::remove_file(list.join("usb3")).unwrap();
    assert!(usb_devices(&list).is_err());
}

#[test]
fn only_time_between_two_looks_counts_as_absent() {
    let mut run = Run::new();
    run.reach_unplug();
    run.unplug();
    // A look every 900 ms. What happened during the first and the last one is
    // unknown.
    let first = run.now + ms(250);
    let mut looks = 0;
    let step = loop {
        let began = first + ms(900) * looks;
        let progress = run.cycle.advance(&View {
            began,
            ended: began + ms(if looks == 0 { 700 } else { 90 }),
            devices: run.devices.clone(),
            endpoint: None,
        });
        looks += 1;
        run.now = began;
        match progress.unwrap().step {
            Step::KeepUnplugged(_) => (),
            step => break step,
        }
    };
    assert_eq!(step, Step::PlugIn);
    // From 700 ms to the start of the look at 10 800 ms, not to its end.
    assert_eq!(looks, 13);
    run.plug(8, "hid-2");
    run.look().unwrap();
    assert_eq!(run.cycle.returned().unwrap().absent, ms(10_100));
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
