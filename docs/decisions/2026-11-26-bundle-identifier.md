# Bundle identifier com.webry.caldr

- Status: accepted
- Date: 2026-11-26
- Trace: omp session 01a2190e-473e-754b-aed4-5cc4eff504a3

## Context

The first scaffold used `dev.wds.caldr`. On Android the identifier is the `applicationId`: the app's
identity for installs, updates and its data folder. It cannot change after a release without users
losing their data.

## Options

- **dev.wds.caldr**: the scaffold's default.
- **com.webry.caldr**: the owner's domain.

## Decision

`com.webry.caldr`, chosen by the owner before any release. `src-tauri/gen/android` was regenerated with
`cargo tauri android init` to move the Kotlin package.

## Consequences

Frozen from the first published build on.
