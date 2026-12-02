use super::*;

fn folder() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("device.json");
    (dir, path)
}

#[test]
fn without_a_file_the_defaults_apply_and_nothing_is_written() {
    let (_dir, path) = folder();
    let device = Device::open(&path);
    assert_eq!(
        device.settings(),
        DeviceSettings {
            close_to_tray: true,
            start_at_login: false,
            maps: MapsChoice::System,
            weather_place: None,
            precipitation: PrecipitationShown::Chance,
        }
    );
    assert_eq!(device.refusal(), None);
    assert!(!path.exists());
}

#[test]
fn a_change_survives_reopening() {
    let (_dir, path) = folder();
    let mut device = Device::open(&path);
    device.set_close_to_tray(false).unwrap();
    device.set_start_at_login(true).unwrap();
    let settings = Device::open(&path).settings();
    assert!(!settings.close_to_tray);
    assert!(settings.start_at_login);
    let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(written["version"], 1);
    assert!(!path.with_extension("partial").exists());
}

#[test]
fn fields_a_newer_build_wrote_are_kept() {
    let (_dir, path) = folder();
    fs::write(
        &path,
        r#"{"version":1,"start_at_login":true,"peers":[{"name":"phone"}]}"#,
    )
    .unwrap();
    let mut device = Device::open(&path);
    assert!(device.settings().close_to_tray, "a missing field defaults");
    assert!(device.settings().start_at_login);
    device.set_close_to_tray(false).unwrap();
    let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(written["peers"][0]["name"], "phone");
    assert_eq!(written["close_to_tray"], false);
    assert_eq!(written["start_at_login"], true);
}

/// The backup key and device this device agreed to start unset (a file from before them opens as
/// it did), and survive reopening and a setting change.
#[test]
fn the_backup_key_and_device_agreed_to_survive_reopening() {
    let (_dir, path) = folder();
    fs::write(&path, r#"{"version":1,"close_to_tray":false}"#).unwrap();
    let mut device = Device::open(&path);
    assert_eq!(device.backup_key_used(), None);
    assert_eq!(device.backup_device_known(), None);
    device.set_backup_key_used("age1first").unwrap();
    device.set_backup_device_known("ab12").unwrap();
    device.set_close_to_tray(true).unwrap();
    let reopened = Device::open(&path);
    assert_eq!(reopened.backup_key_used().as_deref(), Some("age1first"));
    assert_eq!(reopened.backup_device_known().as_deref(), Some("ab12"));
    assert!(reopened.settings().close_to_tray);
}

/// Keeping copies starts off (a file from before it opens as it did), and survives reopening and
/// another setting's change.
#[test]
fn keeping_copies_survives_reopening() {
    let (_dir, path) = folder();
    fs::write(&path, r#"{"version":1,"close_to_tray":false}"#).unwrap();
    let mut device = Device::open(&path);
    assert!(!device.keeps_copies());
    device.set_keeps_copies(true).unwrap();
    device.set_close_to_tray(true).unwrap();
    let mut reopened = Device::open(&path);
    assert!(reopened.keeps_copies());
    reopened.set_keeps_copies(false).unwrap();
    let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(written.get("keeps_copies"), None, "off is left out");
}

/// No calendar is hidden in a file from before hiding (it opens as it did); hidden ones survive
/// reopening and another setting's change, and showing one again leaves the rest hidden.
#[test]
fn hidden_calendars_survive_reopening() {
    let (_dir, path) = folder();
    fs::write(&path, r#"{"version":1,"close_to_tray":false}"#).unwrap();
    let work = TypeId::parse("00000000-0000-0000-0000-000000000002").unwrap();
    let home = TypeId::parse("00000000-0000-0000-0000-000000000003").unwrap();
    let mut device = Device::open(&path);
    assert_eq!(device.hidden_types(), []);
    assert!(!device.settings().close_to_tray);
    device.set_type_hidden(work, true).unwrap();
    device.set_type_hidden(home, true).unwrap();
    device.set_type_hidden(work, true).unwrap();
    device.set_close_to_tray(true).unwrap();
    let mut reopened = Device::open(&path);
    assert_eq!(reopened.hidden_types(), [work, home]);
    reopened.set_type_hidden(work, false).unwrap();
    assert_eq!(Device::open(&path).hidden_types(), [home]);
    reopened.set_type_hidden(home, false).unwrap();
    let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(written.get("hidden_types"), None, "none hidden is left out");
}

/// Hiding a calendar in a file refused at start reads the mended file first, so what it hid stays.
#[test]
fn hiding_in_a_mended_file_keeps_what_it_hid() {
    let (_dir, path) = folder();
    fs::write(&path, "{not json").unwrap();
    let work = TypeId::parse("00000000-0000-0000-0000-000000000002").unwrap();
    let home = TypeId::parse("00000000-0000-0000-0000-000000000003").unwrap();
    let mut device = Device::open(&path);
    assert_eq!(device.hidden_types(), [], "refused: nothing hidden");
    fs::write(
        &path,
        r#"{"version":1,"hidden_types":["00000000-0000-0000-0000-000000000002"]}"#,
    )
    .unwrap();
    device.set_type_hidden(work, true).unwrap();
    device.set_type_hidden(home, true).unwrap();
    assert_eq!(Device::open(&path).hidden_types(), [work, home]);
}

#[test]
fn when_reminders_were_shown_up_to_survives_reopening_and_a_setting_change() {
    let (_dir, path) = folder();
    let mut device = Device::open(&path);
    assert_eq!(device.reminders_shown_up_to(), None);
    let at: Timestamp = "2026-11-27T10:00:00Z".parse().unwrap();
    device.set_reminders_shown_up_to(at).unwrap();
    let mut reopened = Device::open(&path);
    assert_eq!(reopened.reminders_shown_up_to(), Some(at));
    reopened.set_start_at_login(true).unwrap();
    assert_eq!(Device::open(&path).reminders_shown_up_to(), Some(at));
    let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(written["shown_up_to"], "2026-11-27T10:00:00Z");
}

#[test]
fn an_unreadable_file_is_refused_and_left_untouched() {
    let (_dir, path) = folder();
    for broken in [
        "{not json",
        r#"{"version":1,"close_to_tray":"yes"}"#,
        r#"{"close_to_tray":false}"#,
    ] {
        fs::write(&path, broken).unwrap();
        let mut device = Device::open(&path);
        assert!(device.refusal().is_some(), "{broken} should be refused");
        assert_eq!(device.settings(), DeviceSettings::default());
        assert!(matches!(
            device.set_start_at_login(true),
            Err(DeviceError::Unreadable { .. })
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), broken);
    }
}

#[test]
fn a_file_from_a_newer_layout_is_refused_and_left_untouched() {
    let (_dir, path) = folder();
    let newer = r#"{"version":2,"close_to_tray":false}"#;
    fs::write(&path, newer).unwrap();
    let mut device = Device::open(&path);
    assert!(device.refusal().is_some());
    assert_eq!(device.settings(), DeviceSettings::default());
    assert!(matches!(
        device.set_close_to_tray(true),
        Err(DeviceError::Newer { version: 2, .. })
    ));
    assert_eq!(fs::read_to_string(&path).unwrap(), newer);
}

#[test]
fn a_file_mended_since_start_is_read_again_before_a_change() {
    let (_dir, path) = folder();
    fs::write(&path, "{not json").unwrap();
    let mut device = Device::open(&path);
    fs::write(&path, r#"{"version":1,"close_to_tray":false,"peers":[]}"#).unwrap();
    device.set_start_at_login(true).unwrap();
    assert_eq!(device.refusal(), None);
    let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(written["close_to_tray"], false);
    assert_eq!(written["start_at_login"], true);
    assert_eq!(written["peers"], serde_json::json!([]));
}

#[test]
fn a_file_from_before_the_maps_setting_opens_on_the_system_maps() {
    let (_dir, path) = folder();
    fs::write(&path, r#"{"version":1,"close_to_tray":false}"#).unwrap();
    let mut device = Device::open(&path);
    assert_eq!(device.refusal(), None);
    assert_eq!(device.settings().maps, MapsChoice::System);
    device.set_maps(MapsChoice::Google).unwrap();
    let reopened = Device::open(&path).settings();
    assert_eq!(reopened.maps, MapsChoice::Google);
    assert!(!reopened.close_to_tray);
    let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(written["maps"], "google");
}

#[test]
fn a_maps_choice_a_newer_build_wrote_reads_as_the_default_and_is_kept() {
    let (_dir, path) = folder();
    fs::write(
        &path,
        r#"{"version":1,"maps":{"template":"https://maps.example/?q={label}"}}"#,
    )
    .unwrap();
    let mut device = Device::open(&path);
    assert_eq!(device.refusal(), None);
    assert_eq!(device.settings().maps, MapsChoice::System);
    device.set_start_at_login(true).unwrap();
    let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(
        written["maps"]["template"], "https://maps.example/?q={label}",
        "another setting's change writes it back unchanged"
    );
    device.set_maps(MapsChoice::System).unwrap();
    let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(written["maps"], "system");
}

#[test]
fn the_weather_settings_survive_reopening_and_a_file_from_before_them_opens() {
    let (_dir, path) = folder();
    fs::write(&path, r#"{"version":1,"close_to_tray":false}"#).unwrap();
    let mut device = Device::open(&path);
    assert_eq!(device.settings().weather_place, None);
    let berlin = Place::parse("Berlin", caldr_core::LatLon::new(52.52, 13.4)).unwrap();
    device.set_weather_place(Some(&berlin)).unwrap();
    device
        .set_precipitation(PrecipitationShown::Amount)
        .unwrap();
    let reopened = Device::open(&path).settings();
    assert_eq!(reopened.weather_place, Some(berlin));
    assert_eq!(reopened.precipitation, PrecipitationShown::Amount);
    assert!(!reopened.close_to_tray);
    device.set_weather_place(None).unwrap();
    assert_eq!(Device::open(&path).settings().weather_place, None);
}

#[test]
fn a_weather_place_without_coordinates_reads_as_none() {
    let (_dir, path) = folder();
    fs::write(&path, r#"{"version":1,"weather_place":{"label":"Home"}}"#).unwrap();
    assert_eq!(Device::open(&path).settings().weather_place, None);
}

fn keys(seed: u8) -> DeviceKeys {
    DeviceKeys {
        secret: [seed; KEY_LEN],
        public: [seed.wrapping_add(1); KEY_LEN],
    }
}

fn paired(seed: u8, name: &str) -> PairedDevice {
    PairedDevice {
        key: [seed; KEY_LEN],
        name: name.to_owned(),
        addresses: vec![format!("192.168.1.{seed}:47100")],
    }
}

#[test]
fn keys_are_made_once_and_kept_beside_the_settings() {
    let (_dir, path) = folder();
    let mut device = Device::open(&path);
    device.set_start_at_login(true).unwrap();
    assert_eq!(device.keys(), None);
    assert_eq!(device.keys_or_insert(&keys(1)).unwrap(), keys(1));
    assert_eq!(device.keys_or_insert(&keys(2)).unwrap(), keys(1));
    let mut reopened = Device::open(&path);
    assert_eq!(reopened.keys(), Some(keys(1)));
    assert_eq!(reopened.keys_or_insert(&keys(3)).unwrap(), keys(1));
    assert!(reopened.settings().start_at_login);
    let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(written["keys"]["public"], "02".repeat(KEY_LEN));
    assert!(
        !format!("{:?}", keys(1)).contains(&"01".repeat(KEY_LEN)),
        "no secret in logs"
    );
}

#[test]
fn paired_devices_are_remembered_updated_and_forgotten() {
    let (_dir, path) = folder();
    let mut device = Device::open(&path);
    device.remember_paired(paired(7, "phone")).unwrap();
    device.remember_paired(paired(8, "laptop")).unwrap();
    let mut moved = paired(7, "Pixel");
    moved.addresses = vec!["10.0.0.7:47100".to_owned()];
    device.remember_paired(moved.clone()).unwrap();
    assert_eq!(
        Device::open(&path).paired_devices(),
        [moved.clone(), paired(8, "laptop")]
    );
    device.forget_paired(&[8; KEY_LEN]).unwrap();
    assert_eq!(Device::open(&path).paired_devices(), [moved]);
}

#[test]
fn what_a_newer_build_keeps_about_a_paired_device_survives() {
    let (_dir, path) = folder();
    let key = "07".repeat(KEY_LEN);
    fs::write(
        &path,
        format!(r#"{{"version":1,"paired":[{{"key":"{key}","name":"phone","seen_on":"wifi"}}]}}"#),
    )
    .unwrap();
    let mut device = Device::open(&path);
    device.remember_paired(paired(7, "Pixel")).unwrap();
    let written: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(written["paired"][0]["name"], "Pixel");
    assert_eq!(written["paired"][0]["seen_on"], "wifi");
}

#[test]
fn when_a_paired_device_last_synced_survives_reopening_and_its_updates() {
    let (_dir, path) = folder();
    let mut device = Device::open(&path);
    let at: Timestamp = "2026-11-27T10:00:00Z".parse().unwrap();
    device.set_last_synced(&[7; KEY_LEN], at).unwrap();
    assert!(!path.exists(), "a device not paired is left out");
    device.remember_paired(paired(7, "phone")).unwrap();
    assert_eq!(device.last_synced(&[7; KEY_LEN]), None);
    device.set_last_synced(&[7; KEY_LEN], at).unwrap();
    device.remember_paired(paired(7, "Pixel")).unwrap();
    device.update_paired(paired(7, "Pixel 8")).unwrap();
    let reopened = Device::open(&path);
    assert_eq!(reopened.last_synced(&[7; KEY_LEN]), Some(at));
    assert_eq!(reopened.paired_devices(), [paired(7, "Pixel 8")]);
    assert_eq!(reopened.last_synced(&[8; KEY_LEN]), None);
}

#[test]
fn a_name_given_to_this_device_survives_reopening() {
    let (_dir, path) = folder();
    let mut device = Device::open(&path);
    assert_eq!(device.name(), None);
    device.set_name("Desk".to_owned()).unwrap();
    assert_eq!(Device::open(&path).name().as_deref(), Some("Desk"));
}

/// A damaged key must not make the device a new identity, nor drop a pairing: the whole file is
/// refused, nothing is paired, and nothing is written.
#[test]
fn a_key_that_does_not_read_refuses_the_file() {
    let (_dir, path) = folder();
    // A secret one character short: the other 63 must not show up in the refusal.
    let secret = "ab".repeat(KEY_LEN);
    let damaged = format!(
        r#"{{"version":1,"keys":{{"secret":"{}","public":"00"}}}}"#,
        &secret[1..]
    );
    fs::write(&path, &damaged).unwrap();
    let mut device = Device::open(&path);
    let refusal = device.refusal().unwrap().to_owned();
    assert!(!refusal.contains(&secret[1..20]), "{refusal}");
    assert_eq!(device.keys(), None);
    assert!(device.keys_or_insert(&keys(1)).is_err());
    assert_eq!(device.paired_devices(), Vec::<PairedDevice>::new());
    assert_eq!(fs::read_to_string(&path).unwrap(), damaged);
}

/// The file holds the private key: on Unix, Android included, only its owner reads it, made so on
/// opening when an older build left it readable by others, and on every write (a crash's leftover
/// readable by others too).
#[cfg(unix)]
#[test]
fn only_the_owner_can_read_the_file() {
    use std::os::unix::fs::PermissionsExt;

    let (_dir, path) = folder();
    let mode = |path: &std::path::Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    fs::write(&path, r#"{"version":1}"#).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    let mut device = Device::open(&path);
    assert_eq!(mode(&path), 0o600, "on opening");

    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    let partial = path.with_extension("partial");
    fs::write(&partial, "left by a crash").unwrap();
    fs::set_permissions(&partial, fs::Permissions::from_mode(0o644)).unwrap();
    device.keys_or_insert(&keys(1)).unwrap();
    assert_eq!(mode(&path), 0o600, "on writing");
}
