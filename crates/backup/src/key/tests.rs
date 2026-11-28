use std::fmt::Write as _;

use super::*;

/// The all-zero key, BIP39's own first test vector: 23 × "abandon", then "art".
const ZERO_WORDS: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon \
                          abandon abandon abandon abandon abandon abandon abandon abandon abandon \
                          abandon abandon abandon abandon abandon art";

#[test]
fn a_new_key_is_24_words_and_a_key_file_that_both_give_it_back() {
    let made = NewKey::generate().unwrap();
    assert_eq!(made.words.len(), WORDS);
    assert!(
        made.words
            .iter()
            .all(|word| Language::English.find_word(word).is_some())
    );
    assert!(made.file_text.contains("AGE-SECRET-KEY-1"));
    assert!(made.file_text.contains(&made.words.join(" ")[..20]));
    let from_words = SecretKey::parse(&made.words.join(" ")).unwrap();
    let from_file = SecretKey::parse(&made.file_text).unwrap();
    assert_eq!(from_words.public(), made.public);
    assert_eq!(from_file.public(), made.public);
    assert_ne!(NewKey::generate().unwrap().public, made.public);
}

#[test]
fn the_words_are_bip39_english_of_the_private_key() {
    let made = NewKey::from_secret(&[0; SECRET_LEN]).unwrap();
    assert_eq!(made.words.join(" "), ZERO_WORDS);
}

/// Words and key file give back the very key, all 256 bits, not only one with the same public half.
#[test]
fn words_and_key_file_give_back_the_exact_key() {
    let secret = [9; SECRET_LEN];
    let made = NewKey::from_secret(&secret).unwrap();
    let original = SecretKey::from_secret(&secret).unwrap();
    let text = |key: &SecretKey| key.0.to_string().expose_secret().to_owned();
    let from_words = SecretKey::parse(&made.words.join(" ")).unwrap();
    let from_file = SecretKey::parse(&made.file_text).unwrap();
    assert_eq!(text(&from_words), text(&original));
    assert_eq!(text(&from_file), text(&original));
    assert!(made.file_text.contains(&text(&original)));
}

/// Typed back as a person might: numbered, in capitals, over several lines.
#[test]
fn words_are_read_however_they_are_written_down() {
    let made = NewKey::from_secret(&[7; SECRET_LEN]).unwrap();
    let mut typed = String::new();
    for (index, word) in made.words.iter().enumerate() {
        writeln!(typed, "{}. {}", index + 1, word.to_uppercase()).unwrap();
    }
    assert_eq!(SecretKey::parse(&typed).unwrap().public(), made.public);
}

#[test]
fn words_that_are_not_a_key_are_refused_in_plain_words() {
    let short = ZERO_WORDS.rsplit_once(' ').unwrap().0;
    let error = SecretKey::parse(short).unwrap_err();
    assert!(matches!(error, BackupError::WordCount { found: 23 }));
    assert_eq!(error.to_string(), "The key is 24 words; that was 23");

    let typo = ZERO_WORDS.replace("art", "artt");
    let error = SecretKey::parse(&typo).unwrap_err();
    assert_eq!(error.to_string(), "Word 24 isn't one of the key's words");
    assert!(!format!("{error:?}").contains("artt"));

    let wrong = ZERO_WORDS.replace("art", "abandon");
    let error = SecretKey::parse(&wrong).unwrap_err();
    assert!(matches!(error, BackupError::WrongWords));
}

#[test]
fn a_damaged_key_file_is_refused() {
    let made = NewKey::from_secret(&[1; SECRET_LEN]).unwrap();
    let damaged = made
        .file_text
        .replace("AGE-SECRET-KEY-1", "AGE-SECRET-KEY-1Q");
    assert!(matches!(
        SecretKey::parse(&damaged),
        Err(BackupError::DamagedKey)
    ));
}

#[test]
fn the_public_half_reads_back_from_its_text() {
    let made = NewKey::from_secret(&[2; SECRET_LEN]).unwrap();
    let text = made.public.to_string();
    assert!(text.starts_with("age1"));
    assert_eq!(PublicKey::parse(&text).unwrap(), made.public);
    assert!(matches!(
        PublicKey::parse("age1nope"),
        Err(BackupError::BadPublicKey)
    ));
}

/// The `age` tool opens a backup with the key file: it is age's own identity file.
#[test]
fn the_key_file_is_an_age_identity_file() {
    use std::io::Read as _;

    let made = NewKey::generate().unwrap();
    let sealed = crate::encrypt(b"the calendar", &made.public).unwrap();
    let identities = age::IdentityFile::from_buffer(made.file_text.as_bytes())
        .unwrap()
        .into_identities()
        .unwrap();
    let mut opened = age::Decryptor::new(sealed.as_slice())
        .unwrap()
        .decrypt(
            identities
                .iter()
                .map(|identity| identity.as_ref() as &dyn age::Identity),
        )
        .unwrap();
    let mut plaintext = Vec::new();
    opened.read_to_end(&mut plaintext).unwrap();
    assert_eq!(plaintext, b"the calendar");
}
