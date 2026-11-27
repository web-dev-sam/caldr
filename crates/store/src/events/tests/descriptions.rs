//! A description change merges with typing on another device, and stays fast however long the
//! description and however much of it changed.

use std::fmt::Write as _;
use std::path::Path;

use super::*;
use crate::events::write::description::within_edits;

/// About `bytes` of numbered lines, each starting with `word`.
fn lines(word: &str, bytes: usize) -> String {
    let mut text = String::new();
    let mut number = 0;
    while text.len() < bytes {
        writeln!(text, "{word} {number}: bring the card and the notes.").unwrap();
        number += 1;
    }
    text
}

/// A store holding one event with `description`, and a copy of it on another device.
fn two_devices(folder: &Path, description: &str) -> (Store, Store, EventId) {
    let mut store = open(folder.join("caldr.automerge"));
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let mut new = input(
        work.id,
        "Planning",
        at(date(2026, 11, 26).at(9, 0, 0, 0), 20),
    );
    new.description = description.to_owned();
    let added = store.add_event(new).unwrap();
    store.doc.set_actor(ActorId::from([0xFF; 16]));
    let elsewhere = Store {
        path: folder.join("elsewhere.automerge"),
        doc: store.doc.fork().with_actor(ActorId::from([0x00; 16])),
        zones: Box::new(TestZones),
        index: HashMap::new(),
        saved_heads: Vec::new(),
    };
    (store, elsewhere, added.id)
}

fn describe(store: &mut Store, id: EventId, description: &str) {
    store
        .update_event(
            id,
            patch(EventPatch {
                description: Some(description.to_owned()),
                ..EventPatch::default()
            }),
        )
        .unwrap();
}

/// Typing near the start of a long description on one device and near its end on another: both
/// edits survive, each where it was typed.
#[test]
fn typing_in_a_long_description_on_two_devices_merges() {
    let folder = tempfile::tempdir().unwrap();
    let original = lines("Line", 10_000);
    let (mut store, mut elsewhere, id) = two_devices(folder.path(), &original);

    let start = original.replacen("Line 3: bring", "Line 3: please bring", 1);
    describe(&mut elsewhere, id, &start);
    let end = original.replacen(
        "Line 240: bring the card",
        "Line 240: bring the blue card",
        1,
    );
    describe(&mut store, id, &end);
    store.doc.merge(&mut elsewhere.doc).unwrap();

    assert_ne!(start, original);
    assert_ne!(end, original);
    let both = start.replacen(
        "Line 240: bring the card",
        "Line 240: bring the blue card",
        1,
    );
    assert_eq!(stored(&store, id, &[DESCRIPTION]), Some(both));
}

/// Rewriting a 100 kB description whole takes well under a second (Automerge's character diff took
/// about a minute in a release build), and a word typed into it on another device meanwhile is kept.
#[test]
fn rewriting_a_long_description_is_fast_and_keeps_typing_elsewhere() {
    let folder = tempfile::tempdir().unwrap();
    let original = lines("Line", 100_000);
    let (mut store, mut elsewhere, id) = two_devices(folder.path(), &original);

    let typed = original.replacen("Line 50: bring", "Line 50: [phone]bring", 1);
    describe(&mut elsewhere, id, &typed);
    let rewrite = lines("Row", 100_000);
    let rewriting = Instant::now();
    describe(&mut store, id, &rewrite);
    let rewritten = rewriting.elapsed();
    assert_eq!(stored(&store, id, &[DESCRIPTION]).as_ref(), Some(&rewrite));
    store.doc.merge(&mut elsewhere.doc).unwrap();

    let merged = stored(&store, id, &[DESCRIPTION]).unwrap();
    assert!(merged.contains("[phone]"), "the phone's typing was lost");
    assert_eq!(merged.replacen("[phone]", "", 1), rewrite);
    // Generous for a debug build on a busy machine (about 0.5 s in a release build).
    assert!(
        rewritten < Duration::from_secs(10),
        "rewrite took {rewritten:?}"
    );
}

/// Pasting a long block, too big a change to diff character by character, into a description with
/// accents and emoji before it: the paste lands where it was made, and a fix typed near the start
/// on another device meanwhile stays where it was typed.
#[test]
fn a_long_paste_splices_only_what_changed() {
    let folder = tempfile::tempdir().unwrap();
    let original = format!("Café ☕ with 🎉 Zoë\n{}", lines("Line", 2_000));
    let (mut store, mut elsewhere, id) = two_devices(folder.path(), &original);

    let fixed = original.replacen("Zoë", "Zoë and Anaïs", 1);
    describe(&mut elsewhere, id, &fixed);
    let paste = lines("Pasted", 5_000);
    let middle = original.find("Line 20:").unwrap();
    let pasted = format!("{}{paste}{}", &original[..middle], &original[middle..]);
    describe(&mut store, id, &pasted);
    assert_eq!(stored(&store, id, &[DESCRIPTION]).as_ref(), Some(&pasted));
    store.doc.merge(&mut elsewhere.doc).unwrap();

    assert_eq!(
        stored(&store, id, &[DESCRIPTION]),
        Some(pasted.replacen("Zoë", "Zoë and Anaïs", 1))
    );
}

/// Two small edits far apart in one save, while another device deletes a line between them: the
/// deleted line stays deleted.
#[test]
fn two_edits_far_apart_keep_a_deletion_between_them() {
    let folder = tempfile::tempdir().unwrap();
    let original = lines("Line", 10_000);
    let (mut store, mut elsewhere, id) = two_devices(folder.path(), &original);

    let line_100 = "Line 100: bring the card and the notes.\n";
    describe(&mut elsewhere, id, &original.replacen(line_100, "", 1));
    let edited = original
        .replacen("Line 3: bring", "Line 3: please bring", 1)
        .replacen(
            "Line 240: bring the card",
            "Line 240: bring the blue card",
            1,
        );
    describe(&mut store, id, &edited);
    store.doc.merge(&mut elsewhere.doc).unwrap();

    assert!(edited.contains(line_100));
    assert_eq!(
        stored(&store, id, &[DESCRIPTION]),
        Some(edited.replacen(line_100, "", 1))
    );
}

/// A paste too big to diff character by character and an edit far from it in one save, while
/// another device deletes a line between them: the paste and the edit land, the line stays deleted.
#[test]
fn a_long_paste_and_a_far_edit_keep_a_deletion_between_them() {
    let folder = tempfile::tempdir().unwrap();
    let original = lines("Line", 10_000);
    let (mut store, mut elsewhere, id) = two_devices(folder.path(), &original);

    let line_100 = "Line 100: bring the card and the notes.\n";
    describe(&mut elsewhere, id, &original.replacen(line_100, "", 1));
    let middle = original.find("Line 20:").unwrap();
    let pasted = format!(
        "{}{}{}",
        &original[..middle],
        lines("Pasted", 2_000),
        &original[middle..]
    )
    .replacen(
        "Line 240: bring the card",
        "Line 240: bring the blue card",
        1,
    );
    describe(&mut store, id, &pasted);
    store.doc.merge(&mut elsewhere.doc).unwrap();

    assert!(pasted.contains(line_100) && pasted.contains("blue card"));
    assert_eq!(
        stored(&store, id, &[DESCRIPTION]),
        Some(pasted.replacen(line_100, "", 1))
    );
}

#[test]
fn within_edits_counts_insertions_and_deletions_up_to_the_limit() {
    let cases: [(&str, &str, usize, bool); 10] = [
        ("", "", 0, true),
        ("abc", "abc", 0, true),
        ("abc", "axc", 2, true),
        ("abc", "axc", 1, false),
        ("", "abc", 3, true),
        ("", "abc", 2, false),
        ("abc", "", 3, true),
        ("abc", "", 2, false),
        ("abcd", "badc", 4, true),
        ("abcd", "badc", 3, false),
    ];
    for (old, new, limit, within) in cases {
        assert_eq!(
            within_edits(old.as_bytes(), new.as_bytes(), limit),
            within,
            "{old:?} to {new:?} within {limit}"
        );
    }
}

/// Changes too big to diff character by character, spliced hunk by hunk: the stored text is exactly
/// the new one, with accents, emoji and lines removed, replaced and added all over.
#[test]
fn changes_spliced_hunk_by_hunk_store_the_new_text() {
    let folder = tempfile::tempdir().unwrap();
    let original = format!(
        "Zoë 🎉\n{}café ☕\n{}",
        lines("Line", 4_000),
        lines("Row", 4_000)
    );
    let mut store = open(folder.path().join("caldr.automerge"));
    let work = store.add_type(TypeName::parse("Work").unwrap()).unwrap();
    let mut new = input(work.id, "Notes", at(date(2026, 11, 26).at(9, 0, 0, 0), 20));
    new.description = original.clone();
    let id = store.add_event(new).unwrap().id;

    let changes = [
        original
            .replacen("Line 10: bring the card and the notes.\n", "", 1)
            .replacen("café", "Café, ☕☕", 1)
            .replacen("Row 50:", &lines("Added 🎉", 1_500), 1)
            .replacen("Row 90: bring", "Row 90: never bring", 1),
        lines("Rewritten", 8_000),
        format!(
            "{}{}",
            lines("Before", 1_200),
            original.replace("card", "kaart")
        ),
    ];
    for change in changes {
        describe(&mut store, id, &change);
        assert_eq!(stored(&store, id, &[DESCRIPTION]), Some(change));
        describe(&mut store, id, &original);
        assert_eq!(stored(&store, id, &[DESCRIPTION]).as_ref(), Some(&original));
    }
}
