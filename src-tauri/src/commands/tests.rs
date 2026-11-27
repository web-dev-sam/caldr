use super::checked_link;

#[test]
fn only_web_and_email_links_are_opened() {
    assert_eq!(
        checked_link(" https://example.org/a b ").as_deref(),
        Some("https://example.org/a%20b")
    );
    assert_eq!(
        checked_link("HTTP://Example.org").as_deref(),
        Some("http://example.org/")
    );
    assert_eq!(
        checked_link("mailto:ana@example.org").as_deref(),
        Some("mailto:ana@example.org")
    );
    for refused in [
        "file:///etc/passwd",
        "javascript:alert(1)",
        "tel:+31201234567",
        "example.org",
        "",
    ] {
        assert_eq!(checked_link(refused), None, "{refused}");
    }
}
