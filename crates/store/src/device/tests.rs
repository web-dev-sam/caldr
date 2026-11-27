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
