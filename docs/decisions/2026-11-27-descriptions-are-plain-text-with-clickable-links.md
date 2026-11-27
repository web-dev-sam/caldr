# Descriptions are plain text with clickable links

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21b32-0d17-7515-8927-dffa95284b17

## Context

An event's description is stored as Automerge `Text`, so two devices editing it offline merge character
by character. People paste meeting links, addresses and notes into it; Google exports put plain text
there. The editor is a panel on desktop and a bottom sheet on a phone.

## Options

- **Plain text, links made clickable**: what is typed is what is shown; the view turns `http(s)://…`
  runs into links. No syntax to learn, and an imported description reads as it did in Google.
- **Markdown**: headings and lists, but the stored text then holds syntax a newcomer sees as stray
  characters wherever it is not rendered (the phone's editing field, an `.ics` export, another client).
  Character-level merges can break markup (an unclosed `**` from one side), and rendering it safely
  needs a parser and HTML sanitising in the frontend.
- **Rich text (Automerge marks)**: real formatting that merges, but a rich editor on both platforms for
  a field most events leave empty.

## Decision

Plain text in an Automerge `Text`, with links made clickable when shown. It keeps the field obvious
(minimal, no hidden syntax), survives merges and `.ics` round trips unchanged, and needs no parser.

## Consequences

No bold, headings or lists. Link detection lives in one place in the frontend view and opens links in
the system browser. If people keep writing structure by hand (bullets, checklists), revisit with marks
rather than Markdown.
