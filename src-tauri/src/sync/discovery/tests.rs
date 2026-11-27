use super::*;

const ID: &str = "0123456789abcdef0123456789abcdef";

fn resolved(id: &str, txt: &[(&str, &str)]) -> ServiceEvent {
    let info = ServiceInfo::new(
        SERVICE,
        id,
        &format!("{id}.local."),
        "192.168.1.20,10.0.0.5",
        47_100,
        txt,
    )
    .unwrap();
    ServiceEvent::ServiceResolved(Box::new(info.as_resolved_service()))
}

fn nobody_paired(_: &str) -> bool {
    false
}

fn showing_at(address: &str) -> Found {
    Found {
        addresses: vec![address.parse().unwrap()],
        nameplate: Some("12".to_owned()),
    }
}

#[test]
fn a_resolved_device_is_found_at_its_addresses_with_its_nameplate() {
    let mut found = BTreeMap::new();
    assert_eq!(
        follow(
            &mut found,
            resolved(ID, &[(PAIR, "12")]),
            "other",
            nobody_paired
        ),
        Some(ID.to_owned())
    );
    assert_eq!(
        found[ID],
        Found {
            addresses: vec![
                "10.0.0.5:47100".parse().unwrap(),
                "192.168.1.20:47100".parse().unwrap()
            ],
            nameplate: Some("12".to_owned()),
        }
    );
    follow(&mut found, resolved(ID, &[]), "other", nobody_paired);
    assert_eq!(found[ID].nameplate, None, "the window closed");
    let removed = ServiceEvent::ServiceRemoved(SERVICE.to_owned(), format!("{ID}.{SERVICE}"));
    assert_eq!(
        follow(&mut found, removed, "other", nobody_paired),
        Some(ID.to_owned())
    );
    assert_eq!(found, BTreeMap::new());
}

#[test]
fn this_device_and_services_that_are_not_caldr_devices_are_passed_over() {
    let mut found = BTreeMap::new();
    assert_eq!(
        follow(&mut found, resolved(ID, &[]), ID, nobody_paired),
        None
    );
    assert_eq!(
        follow(&mut found, resolved("printer", &[]), "other", nobody_paired),
        None
    );
    assert_eq!(
        follow(
            &mut found,
            resolved(&"g".repeat(32), &[]),
            "other",
            nobody_paired
        ),
        None
    );
    assert_eq!(
        follow(
            &mut found,
            ServiceEvent::SearchStarted(SERVICE.to_owned()),
            "other",
            nobody_paired
        ),
        None
    );
    assert_eq!(found, BTreeMap::new());
}

#[test]
fn made_up_devices_fill_what_is_found_only_up_to_a_bound_and_paired_ones_still_get_in() {
    let mut found = BTreeMap::new();
    for fake in 0..MAX_FOUND * 2 {
        follow(
            &mut found,
            resolved(&format!("{fake:032x}"), &[]),
            "other",
            nobody_paired,
        );
    }
    assert_eq!(found.len(), MAX_FOUND);
    let paired = |id: &str| id == ID;
    assert_eq!(
        follow(&mut found, resolved(ID, &[]), "other", paired),
        Some(ID.to_owned())
    );
    assert!(found.contains_key(ID));
}

#[test]
fn a_code_goes_to_the_one_device_showing_it_and_to_none_when_several_do() {
    let mut found = BTreeMap::new();
    assert_eq!(showing(&found, "12"), Ok(None));
    found.insert("a".repeat(32), showing_at("192.168.1.20:47100"));
    found.insert(
        "b".repeat(32),
        Found {
            nameplate: Some("34".to_owned()),
            ..showing_at("192.168.1.21:47100")
        },
    );
    assert_eq!(
        showing(&found, "12"),
        Ok(Some(vec!["192.168.1.20:47100".parse().unwrap()]))
    );
    found.insert("c".repeat(32), showing_at("192.168.1.22:47100"));
    assert_eq!(showing(&found, "12"), Err(SyncFailure::SeveralShowing));
}

#[test]
fn an_advertisement_is_a_valid_service() {
    // What `Discovery::advertise` registers, without a daemon: the daemon checks these names.
    let id = PublicKey([0xab; 32]).device_id();
    let info = ServiceInfo::new(
        SERVICE,
        &id,
        &format!("{id}.local."),
        (),
        47_100,
        &[(PAIR, "12")][..],
    )
    .unwrap();
    assert_eq!(info.get_fullname(), format!("{id}.{SERVICE}"));
    assert_eq!(device_id(info.get_fullname()), Some(id));
}
