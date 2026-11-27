use super::*;

#[test]
fn folds_at_75_octets_without_splitting_characters() {
    let mut out = Out(String::new());
    let long = format!("SUMMARY:{}", "äöü€😀".repeat(20));
    out.line(&long);
    let physical: Vec<&str> = out.0.split("\r\n").filter(|l| !l.is_empty()).collect();
    assert!(physical.len() > 1);
    assert!(physical.iter().all(|l| l.len() <= FOLD_AT), "{physical:?}");
    assert!(physical[1..].iter().all(|l| l.starts_with(' ')));
    let unfolded: String = physical
        .iter()
        .enumerate()
        .map(|(i, l)| if i == 0 { *l } else { &l[1..] })
        .collect();
    assert_eq!(unfolded, long);
}

#[test]
fn short_lines_are_not_folded() {
    let mut out = Out(String::new());
    let exact = format!("X:{}", "a".repeat(FOLD_AT - 2));
    out.line(&exact);
    assert_eq!(out.0, format!("{exact}\r\n"));
}
