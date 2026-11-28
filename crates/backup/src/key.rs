//! The backup key: an age X25519 key pair that protects only the backups. Devices keep the public
//! half, which can only lock; the private half is shown once, as 24 words and as a key file, and is
//! never stored. Restoring asks for either.
//!
//! The words are the private key's 32 bytes in BIP39 English: 256 bits and an 8-bit checksum, so a
//! mistyped word is caught before any backup is tried. The key file is age's own identity file, so
//! the `age` tool opens caldr's backups with it too.

use std::fmt;

use age::secrecy::ExposeSecret;
use age::x25519::{Identity, Recipient};
use bech32::{Bech32, Hrp};
use bip39::{Language, Mnemonic};
use zeroize::Zeroizing;

use crate::BackupError;

/// How many words the private half is shown as.
pub const WORDS: usize = 24;
const SECRET_LEN: usize = 32;
/// What age's text of a private key starts with.
const SECRET_PREFIX: &str = "AGE-SECRET-KEY-";

/// The public half: it locks backups and cannot open them. Its text is age's `age1…`.
#[derive(Clone, PartialEq, Eq)]
pub struct PublicKey(Recipient);

impl PublicKey {
    /// Reads the public half as [`PublicKey`]'s `Display` writes it.
    pub fn parse(text: &str) -> Result<Self, BackupError> {
        text.trim()
            .parse::<Recipient>()
            .map(Self)
            .map_err(|_| BackupError::BadPublicKey)
    }

    pub(crate) fn recipient(&self) -> &Recipient {
        &self.0
    }
}

impl fmt::Display for PublicKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "PublicKey({self})")
    }
}

/// The private half, as the person gives it back to restore.
pub struct SecretKey(Identity);

impl SecretKey {
    /// Reads the key from what the person gives: a key file's text (its `AGE-SECRET-KEY-1…` line;
    /// lines starting with `#` are comments), or the 24 words, in any case, separated by anything
    /// that is not a letter (numbering included).
    pub fn parse(text: &str) -> Result<Self, BackupError> {
        let line = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.starts_with('#'))
            .find(|line| {
                line.get(..SECRET_PREFIX.len())
                    .is_some_and(|start| start.eq_ignore_ascii_case(SECRET_PREFIX))
            });
        match line {
            Some(line) => Zeroizing::new(line.to_ascii_uppercase())
                .parse::<Identity>()
                .map(Self)
                .map_err(|_| BackupError::DamagedKey),
            None => Self::from_words(text),
        }
    }

    fn from_words(text: &str) -> Result<Self, BackupError> {
        let mut words = Zeroizing::new(Vec::with_capacity(WORDS));
        words.extend(
            text.split(|c: char| !c.is_alphabetic())
                .filter(|word| !word.is_empty())
                .map(str::to_lowercase),
        );
        if words.len() != WORDS {
            return Err(BackupError::WordCount { found: words.len() });
        }
        if let Some(index) = words
            .iter()
            .position(|word| Language::English.find_word(word).is_none())
        {
            return Err(BackupError::UnknownWord {
                position: index + 1,
            });
        }
        let joined = Zeroizing::new(words.join(" "));
        let mnemonic = Mnemonic::parse_in_normalized(Language::English, &joined)
            .map_err(|_| BackupError::WrongWords)?;
        let (entropy, len) = mnemonic.to_entropy_array();
        let entropy = Zeroizing::new(entropy);
        let secret: Zeroizing<[u8; SECRET_LEN]> = Zeroizing::new(
            entropy[..len]
                .try_into()
                .map_err(|_| BackupError::WordCount { found: WORDS })?,
        );
        Self::from_secret(&secret)
    }

    fn from_secret(secret: &[u8; SECRET_LEN]) -> Result<Self, BackupError> {
        let text = bech32::encode_upper::<Bech32>(Hrp::parse_unchecked(SECRET_PREFIX), secret)
            .map(Zeroizing::new)
            .map_err(|_| BackupError::DamagedKey)?;
        text.parse::<Identity>()
            .map(Self)
            .map_err(|_| BackupError::DamagedKey)
    }

    #[must_use]
    pub fn public(&self) -> PublicKey {
        PublicKey(self.0.to_public())
    }

    pub(crate) fn identity(&self) -> &Identity {
        &self.0
    }
}

impl fmt::Debug for SecretKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "SecretKey(for {})", self.public())
    }
}

/// A key pair just made: the public half for the calendar, the private half to show once, as words
/// and as a key file's text. The private half is cleared from memory when this is dropped.
pub struct NewKey {
    pub public: PublicKey,
    /// The private half as [`WORDS`] words, in order.
    pub words: Zeroizing<Vec<String>>,
    /// The private half as a key file: age's key text, with the words and a line on what it is as
    /// comments.
    pub file_text: Zeroizing<String>,
}

/// The key file's first lines, before the words.
const FILE_INTRO: &str = "# caldr backup key: restoring a caldr backup asks for it, and without \
                          it the backups\n# cannot be read. The same key as 24 words:\n";

impl NewKey {
    /// Makes a key pair from the system's random source.
    pub fn generate() -> Result<Self, BackupError> {
        let mut secret = Zeroizing::new([0; SECRET_LEN]);
        getrandom::fill(secret.as_mut()).map_err(|_| BackupError::Random)?;
        Self::from_secret(&secret)
    }

    fn from_secret(secret: &[u8; SECRET_LEN]) -> Result<Self, BackupError> {
        let key = SecretKey::from_secret(secret)?;
        let mut words = Zeroizing::new(Vec::with_capacity(WORDS));
        words.extend(
            Mnemonic::from_entropy_in(Language::English, secret)
                .map_err(|_| BackupError::DamagedKey)?
                .words()
                .map(str::to_owned),
        );
        let identity = key.0.to_string();
        let identity = identity.expose_secret();
        // Written into room made once: a string that grows leaves copies behind as it moves.
        let mut file_text = Zeroizing::new(String::with_capacity(
            FILE_INTRO.len() + identity.len() + WORDS * 10,
        ));
        file_text.push_str(FILE_INTRO);
        for half in words.chunks(WORDS / 2) {
            file_text.push('#');
            for word in half {
                file_text.push(' ');
                file_text.push_str(word);
            }
            file_text.push('\n');
        }
        file_text.push_str(identity);
        file_text.push('\n');
        Ok(Self {
            public: key.public(),
            words,
            file_text,
        })
    }
}

impl fmt::Debug for NewKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "NewKey(public {})", self.public)
    }
}

#[cfg(test)]
mod tests;
