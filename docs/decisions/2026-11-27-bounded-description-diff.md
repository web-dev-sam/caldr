# Bounded description diff

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21d8a-9466-73ac-81a4-ab3d4f64d34d

## Context

A description is an Automerge text, written with `update_text` (a Myers diff over grapheme
clusters) so that typing on two devices at once merges character by character. The diff costs time
in the size of the change times the length of the text, all of it under the store lock. Measured in a
release build, `update_text` alone:

| Description | Small edit | Two edits at the ends | Full rewrite |
| ----------- | ---------- | --------------------- | ------------ |
| 1 kB        | 0.17 ms    | 0.21 ms               | 23 ms        |
| 10 kB       | 1.5 ms     | 1.3 ms                | 627 ms       |
| 100 kB      | 8.7 ms     | 8.5 ms                | 52 s         |

Small edits are cheap at any length; a large change is quadratic. Automerge 0.12 has no deadline on
its diff, and deleting text costs it about 4 µs a character however it is spliced.

## Options

- **Splice the changed middle always** (trim the common start and end, one splice for the rest):
  fast, but two edits far apart become one splice of everything between them, so a concurrent edit
  on another device inside that stretch is duplicated or loses its deletions.
- **Fall back when the trimmed middle is long**: the same loss for two small edits far apart, the
  common case where diffing is cheapest.
- **Replace the text object on a large change**: the cheapest write (about 30 ms at 100 kB), but
  concurrent text objects conflict and one device's whole description wins.
- **Our own bounded edit distance first**: Myers' greedy search on the trimmed bytes, given up past
  1 000 edits, decides; within it `update_text` diffs as before, past it the changed middles are
  diffed by line (the same search over lines, given up past 500) and each changed hunk is spliced,
  its own common start and end trimmed. A pure insert or delete is spliced directly.

## Decision

The bounded probe, then lines. The probe costs about the texts' length plus the bound squared
(2.5 ms at 100 kB when it gives up) and bounds what makes Automerge's diff slow, the number of
edits, so every change it handles cheaply keeps its character-by-character merge. Past it, a paste
and an edit far from it in one save become separate hunks: the lines between them, and what another
device did there, are left alone. Only past 500 changed lines, a rewrite in all but name, is the
whole changed middle replaced in one splice; there a concurrent deletion inside it is undone, while
text typed concurrently survives.

After, release, through the same path (`update_text`'s numbers before):

| 100 kB description                        | Before  | After  |
| ----------------------------------------- | ------- | ------ |
| small edit (a pure insert)                | 8.7 ms  | 2.6 ms |
| two small edits at the ends               | 8.5 ms  | 11 ms  |
| 5 kB paste plus edits at both ends        |         | 4.2 ms |
| every 7th line changed (past 500 lines)   |         | 0.40 s |
| full rewrite                              | 52 s    | 0.42 s |

At 10 kB, every 7th line changed (line hunks) takes 14 ms and a rewrite 60 ms. The slow rows are
nearly all Automerge deleting 100 000 characters.

## Consequences

A rewrite costs time linear in the text, bounded by Automerge's per-character delete. Raising either
bound keeps finer merges for larger changes at about the square of its cost. The probe counts bytes
while Automerge diffs grapheme clusters, so a contrived change (one regional indicator before a run
of flags) can still pass it and diff slowly. Worth revisiting if Automerge gains a deadline on
`update_text` or a cheaper range delete.
