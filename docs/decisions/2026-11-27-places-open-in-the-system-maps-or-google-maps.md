# Places open in the system maps or Google Maps

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21cfa-da5e-766d-9abf-50342186c46d

## Context

The panel's "Open in maps" opened each platform's own maps: a `geo:` link on Android (whatever maps app
the phone answers it with), Apple Maps on macOS and iOS, OpenStreetMap in the browser elsewhere. The
owner uses Google Maps and wants places to open there, without losing the private, keyless default for
everyone else. The setting is per device (`device.json`, never synced): one phone may have Google's app,
a laptop may not.

## Options

- **A free URL template** ("https://…?q={label}"): opens any service, but it is a text field to get
  wrong, needs its own rules (placeholders, schemes caldr may open, encoding) and a refusal for each,
  and almost nobody wants anything but the two choices here. "No setting for something that has a right
  answer"; a template is a small programming language. Lost on that.
- **A list of services** (Google, Apple, OpenStreetMap, Here, Waze everywhere): more URLs to keep right
  and test for choices nobody asked for.
- **Hide the setting where the system already opens Google** (Android, whose `geo:` usually lands in
  Google Maps): `geo:` goes to whichever app the phone chose, which may be OsmAnd or Organic Maps, so
  "Google Maps" is a real choice there too. Hiding it per platform would also make the page differ for
  reasons a person cannot see.
- **The system's maps, or Google Maps**: two values, one control on every platform.

## Decision

`maps` is `system` (the default, today's behaviour unchanged) or `google`, which opens Google Maps' own
documented web address (`https://www.google.com/maps/search/?api=1&query=…`, a pin from coordinates or a
search for the label) on every platform; Google's app answers it where it is installed. Rust names the
platform's own choice for the page (`systemMaps`), so the page never guesses the platform. A value a
newer build wrote reads as `system` and stays in the file until the setting is changed here.

## Consequences

A third service is one more `MapsChoice` value, one URL and one test. A request for many services or a
custom address would be the moment to revisit the template option.
