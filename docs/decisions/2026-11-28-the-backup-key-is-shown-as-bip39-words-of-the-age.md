# The backup key is shown as BIP39 words of the age key

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a221c8-9d5d-730e-bb04-af2ef8735c5d

## Context

The owner wants the backup key's private half shown once as 24 words and as a file or copyable text,
and restoring to take either. An age X25519 private key is 32 bytes: 256 bits. 24 words of a
2048-word list carry 264 bits, room for the key and a checksum.

## Options

- **Words from a list of caldr's own**: nothing to depend on, but a list and a checksum to design and
  get right, and no other tool could read the words.
- **A passphrase-protected age file (scrypt)**: one secret the person picks, but a picked passphrase
  is far weaker than 256 random bits, and the owner asked for a key caldr makes.
- **BIP39 English of the 32 bytes, the file being age's own identity file**: chosen.

## Decision

The words are BIP39 English of the private key's bytes: a published list made to be written down
(the first four letters tell each word apart), with an 8-bit checksum, so a mistyped word is refused
("One of the words is wrong or out of place") before any backup is tried. The key file is age's
identity file (`AGE-SECRET-KEY-1…`) with the words as `#` comments, so `age -d -i key.txt` opens a
backup without caldr. Restoring reads the words in any case, numbered or not, over any lines.

## Consequences

Anyone holding the words or the file can read every backup made with that key; caldr never stores
it, so a lost key loses those backups, as the owner accepted. A new key replaces the public half in
the calendar: backups from then on use it, older ones still need the old key.
