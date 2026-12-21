// Copyright (c) 2026 dacoden
// SPDX-License-Identifier: MPL-2.0
use super::*;

#[test]
fn independent_static_zone_reports_preserve_core_encoding_without_other_zone_commands() {
    for (command, rgb, brightness) in [(7, [1, 2, 3], 20), (8, [100, 50, 25], 40)] {
        let packet = crate::lighting::prepare_solid_lighting_payload(
            command, rgb[0], rgb[1], rgb[2], brightness,
        )
        .unwrap();
        assert_eq!(
            &packet[..8],
            &[command, 7, 10, brightness / 5, 9, rgb[0], rgb[1], rgb[2]]
        );
        assert_eq!(packet[8], calculate_checksum(&packet[..8]));
        assert!(packet[9..].iter().all(|b| *b == 0));
        assert!(
            ![12, 81].contains(&packet[0]),
            "Zone effect must not clear/write override pages"
        );
    }
}

#[test]
fn actuation_rejects_invalid_physical_keys_and_non_finite_values() {
    let mut config = ActuationConfig {
        profile_index: 0,
        layer_index: 0,
        actuation_mm: 1.0,
        rapid_trigger: None,
        deadzone_mm: None,
        physical_key_id: Some(168),
    };
    assert!(matches!(
        validate_actuation(&config),
        Err(GmmkError::InvalidActuationKey(168))
    ));
    config.physical_key_id = None;
    for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        config.actuation_mm = invalid;
        assert!(validate_actuation(&config).is_err());
    }
}

#[test]
fn checksum_matches_core_complement() {
    assert_eq!(
        calculate_checksum(&[0x1A, 0x00, 0x00, 0x00, 0x13, 0x01, 0x00]),
        0xD1
    );
}

#[test]
fn profile_and_layer_are_packed_into_nibbles() {
    assert_eq!(profile_layer_to_fw_value(2, 1).unwrap(), 0x12);
    assert!(matches!(
        profile_layer_to_fw_value(3, 0),
        Err(GmmkError::InvalidProfile(3))
    ));
}

#[test]
fn actuation_conversions_match_core_values() {
    assert_eq!(mm_to_actuation_fw(0.1).unwrap(), 1);
    assert_eq!(mm_to_actuation_fw(2.0).unwrap(), 19);
    assert_eq!(mm_to_actuation_fw(3.7).unwrap(), 36);
    assert_eq!(mm_to_rapid_trigger_fw(0.2).unwrap(), 1);
    assert_eq!(mm_to_rapid_trigger_fw(1.0).unwrap(), 9);
    assert_eq!(mm_to_deadzone_fw(3.7).unwrap(), 36);
}

#[test]
fn global_actuation_uses_core_default_deadzone() {
    let payload = prepare_actuation_payload(&ActuationConfig {
        profile_index: 0,
        layer_index: 0,
        actuation_mm: 2.0,
        rapid_trigger: None,
        deadzone_mm: None,
        physical_key_id: None,
    })
    .unwrap();

    assert_eq!(payload[0], 0x1A);
    assert_eq!(payload[4], 19);
    assert_eq!(payload[5], 1);
    assert_eq!(payload[25], 36);
    assert_eq!(payload[7], calculate_checksum(&payload[0..7]));
}

#[test]
fn per_key_actuation_uses_core_null_deadzone_value() {
    let payload = prepare_actuation_payload(&ActuationConfig {
        profile_index: 1,
        layer_index: 2,
        actuation_mm: 1.0,
        rapid_trigger: Some(RapidTriggerConfig {
            press_sensitivity_mm: 0.2,
            release_sensitivity_mm: 0.3,
        }),
        deadzone_mm: None,
        physical_key_id: Some(42),
    })
    .unwrap();

    assert_eq!(payload[1], 0x21);
    assert_eq!(payload[3], 128);
    assert_eq!(payload[5], 0);
    assert_eq!(payload[6], 42);
    assert_eq!(payload[9], 1);
    assert_eq!(payload[10], 2);
    assert_eq!(payload[25], 40);
}

#[test]
fn profile_response_requires_received_bytes() {
    let mut reply = [0; 66];
    reply[..4].copy_from_slice(&[0x00, 0x85, 0x02, 0x01]);
    assert_eq!(
        GmmkDevice::parse_profile_response(&reply[..65]).unwrap(),
        (2, 1)
    );
    for len in [0, 2, 4, 64, 66] {
        assert!(matches!(
            GmmkDevice::parse_profile_response(&reply[..len]),
            Err(GmmkError::UnexpectedProfileResponse)
        ));
    }
    for (i, byte) in [(0, 1), (1, 0x89), (2, 3), (3, 3)] {
        let mut bad = reply;
        bad[i] = byte;
        assert!(GmmkDevice::parse_profile_response(&bad[..65]).is_err());
    }
}

#[test]
fn firmware_response_is_decoded_as_little_endian() {
    assert_eq!(
        parse_firmware_version_response(&[0x00, 0xF0, 0x34, 0x12], 0xF0).unwrap(),
        0x1234
    );
    assert!(matches!(
        parse_firmware_version_response(&[0x00, 0x80, 0x34, 0x12], 0xF0),
        Err(GmmkError::UnexpectedFirmwareResponse)
    ));
}

#[test]
fn led_version_uses_only_the_echo_and_version_after_the_report_id() {
    for tail in [0x00, 0x51, 0xab] {
        let mut report = [tail; 65];
        report[..4].copy_from_slice(&[0x00, 0xae, 0x01, 0x01]);
        assert_eq!(
            parse_firmware_version_response(&report, 0xae).unwrap(),
            0x0101
        );
        assert!(parse_firmware_version_response(&report[..3], 0xae).is_err());
        assert!(parse_firmware_version_response(&report[1..], 0xae).is_err());
    }
}

#[test]
fn polling_rate_rejects_values_that_stopped_key_reports() {
    assert_eq!(polling_rate_to_fw(8000).unwrap(), 0);
    assert_eq!(polling_rate_to_fw(4000).unwrap(), 1);
    assert_eq!(polling_rate_to_fw(2000).unwrap(), 2);

    for rate in [1000, 500, 250, 125] {
        assert!(matches!(
            polling_rate_to_fw(rate),
            Err(GmmkError::InvalidPollingRate(rejected)) if rejected == rate
        ));
    }
}

#[test]
fn visualization_reports_match_core_conversion() {
    assert_eq!(parse_visualization_report(&[5, 27, 0]), Some((0, 0)));
    assert_eq!(parse_visualization_report(&[5, 27, 19]), Some((19, 48)));
    assert_eq!(parse_visualization_report(&[5, 27, 40]), Some((40, 100)));
    assert_eq!(parse_visualization_report(&[5, 27, 50]), Some((50, 100)));
    assert_eq!(parse_visualization_report(&[5, 26, 20]), None);
}

#[test]
fn solid_yellow_lighting_matches_core_packets() {
    let keybed = prepare_solid_lighting_payload(7, 255, 255, 0, 100).unwrap();
    let side_leds = prepare_solid_lighting_payload(8, 255, 255, 0, 100).unwrap();

    assert_eq!(&keybed[0..8], &[7, 7, 10, 20, 9, 255, 255, 0]);
    assert_eq!(keybed[8], calculate_checksum(&keybed[0..8]));
    assert_eq!(&side_leds[0..8], &[8, 7, 10, 20, 9, 255, 255, 0]);
    assert_eq!(side_leds[8], calculate_checksum(&side_leds[0..8]));
    assert!(matches!(
        prepare_solid_lighting_payload(7, 255, 255, 0, 101),
        Err(GmmkError::InvalidLightingBrightness(101))
    ));
}

#[test]
fn cyan_comparison_and_independent_restoration_keep_the_original_core_steps() {
    // Pin the actual wire steps, even if a particular LED firmware maps
    // level 20 to a lower gain than level 19. The checksum may be zero.
    for (command, percent, level, sum) in [
        (7, 95, 19, 0x01),
        (7, 100, 20, 0x00),
        (7, 40, 8, 0x0c),
        (8, 40, 8, 0x0b),
    ] {
        let payload = prepare_solid_lighting_payload(command, 0, 203, 255, percent).unwrap();
        let mut expected = [0; 64];
        expected[..9].copy_from_slice(&[command, 7, 10, level, 9, 0, 203, 255, sum]);
        assert_eq!(payload, expected);
        assert_eq!(payload[8], calculate_checksum(&payload[..8]));
    }
}

#[test]
fn per_key_lighting_uses_core_color_and_mode_pages() {
    let keys = [
        PerKeyLighting {
            breathing: false,
            physical_key_id: 0,
            red: 255,
            green: 128,
            blue: 0,
            brightness_percent: 50,
        },
        PerKeyLighting {
            breathing: false,
            physical_key_id: 89,
            red: 0,
            green: 255,
            blue: 255,
            brightness_percent: 100,
        },
    ];
    let payloads = prepare_per_key_lighting_payloads(&keys).unwrap();

    assert_eq!(payloads.colors.len(), 9);
    assert_eq!(payloads.modes.len(), 3);
    assert_eq!(&payloads.colors[0][0..8], &[12, 0, 128, 1, 0, 0, 0, 114]);
    assert_eq!(&payloads.colors[0][8..11], &[128, 64, 0]);
    let key_89_color_offset = 89 * 3;
    let page = key_89_color_offset / PER_KEY_COLOR_PAGE_SIZE;
    let offset = key_89_color_offset % PER_KEY_COLOR_PAGE_SIZE;
    assert_eq!(
        &payloads.colors[page][8 + offset..8 + offset + 3],
        &[0, 255, 255]
    );
    assert_eq!(payloads.modes[0][8], 1);
    assert_eq!(payloads.modes[1][8 + (89 - PER_KEY_MODE_PAGE_SIZE)], 1);
    assert!(matches!(
        prepare_per_key_lighting_payloads(&[]),
        Err(GmmkError::EmptyPerKeyLightingSelection)
    ));
}

#[test]
fn calibration_stages_match_core_state_machine() {
    let stage1 = prepare_calibration_payload(1).unwrap();
    let stage2 = prepare_calibration_payload(2).unwrap();
    let stage3 = prepare_calibration_payload(3).unwrap();
    let stage4 = prepare_calibration_payload(4).unwrap();

    assert_eq!(&stage1[0..2], &[28, 1]);
    assert_eq!(&stage2[0..2], &[28, 0]);
    assert_eq!(&stage3[0..2], &[30, 1]);
    assert_eq!(&stage4[0..2], &[30, 0]);
    assert!(matches!(
        prepare_calibration_payload(5),
        Err(GmmkError::InvalidCalibrationStage(5))
    ));
}

#[test]
fn isolated_wired_iso_badge_matches_stage_c_entire_table() {
    let reports = prepare_per_key_lighting_payloads(&[PerKeyLighting {
        breathing: false,
        physical_key_id: 84,
        red: 255,
        green: 0,
        blue: 0,
        brightness_percent: 100,
    }])
    .unwrap();
    let mut colors = [[0u8; 56]; 9];
    colors[4][28] = 255;
    let mut modes = [[0u8; 56]; 3];
    modes[1][28] = 1;
    assert_eq!((reports.colors.len(), reports.modes.len()), (9, 3));
    for (report, expected) in reports
        .colors
        .iter()
        .chain(&reports.modes)
        .zip(colors.iter().chain(&modes))
    {
        assert_eq!(&report[8..], expected);
    }
}
