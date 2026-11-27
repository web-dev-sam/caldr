# Photon for place search

- Status: accepted
- Date: 2026-11-27
- Trace: omp session 01a21b32-0d17-7515-8927-dffa95284b17

## Context

The location field autocompletes like Google Calendar's, from OpenStreetMap data, merged with places
already used. caldr has one user, no server and no account; a key that must ship inside an APK is not a
secret. The search must work from Android and desktop alike, and tests and `just check` must never reach
a public service.

## Options

- **Public `photon.komoot.io`**: Komoot's Photon instance, OpenStreetMap data, free under fair use, no
  key, autocomplete-friendly (prefix matching, `lang` and a location bias). Rate limits and outages are
  out of our hands.
- **Self-hosted Photon**: same API, no third party, but a server (and a full planet import, ~100 GB) for
  one user: everything caldr avoids.
- **Nominatim**: OpenStreetMap's geocoder; its usage policy forbids autocomplete-as-you-type.
- **Commercial geocoders (Google, Mapbox, …)**: better ranking, but a key, an account and terms that do
  not fit an app with no server.

## Decision

The public Photon instance. Fair use for one person is a handful of requests a day; the frontend waits
250 ms after typing stops and asks only from 3 characters, and shorter queries never leave the device.
The HTTP client sits behind a trait, so tests use a fake and only the running app queries Photon. When
Photon cannot be reached, the past locations still answer and the UI says quietly that search is
offline: the field never blocks on the network.

Each request sends `User-Agent: caldr/<version>`, as Photon's fair-use terms ask, and `lang=` en, de, fr
or it when the system's language is one of those (Photon offers no others), else none. The language
comes from the `sys-locale` crate: it reads the OS setting on every platform without a network call or
a frontend round trip. TLS uses rustls with the bundled Mozilla roots (`webpki-roots`) rather than the
platform verifier, which on Android needs a JNI setup and a Kotlin component; one fixed host does not
need the system's certificate store.

## Consequences

Self-hosting later (or another Photon instance) is a URL change. If Komoot limits or closes the public
instance, or a second user appears, revisit. Queries leave the device with the typed text, the language
and the coordinates of the most-used past place as a bias; nothing else is sent. The bundled roots only
change with a caldr update, so a root rotation on Photon's side would need one.
