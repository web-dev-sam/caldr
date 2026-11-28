/** Sync with the person's other devices: its status, pairing, and what it changed. */
import { Effect, Option, Schema, Stream } from 'effect'

import { invoke } from '@tauri-apps/api/core'

import { commands } from '../generated/bindings'
import { PairingOfferSchema, SyncStatusSchema } from '../generated/schemas'
import { call, heard } from './call'

/** Sync as the pages show it: this device's `name`, the paired `devices` (`id` is what `unpair`
 *  takes; `lastSyncedAt` an instant, `null` before the first sync), whether a pairing code is shown
 *  now, and `canScan`: phones only, the desktop never offers a camera. */
export const SyncStatus = SyncStatusSchema
export type SyncStatus = typeof SyncStatus.Type
export type DeviceStatus = SyncStatus['devices'][number]

/** An open pairing window: `code` as `1234 5678`, `qr` an SVG document of `uri`, `closesAt` the
 *  instant it closes unless a device paired first. */
export const PairingOffer = PairingOfferSchema
export type PairingOffer = typeof PairingOffer.Type

/** Sync changed the calendar (a paired device's edit, or joining another device): refetch the
 *  types and what is shown. */
export const calendarChanges: Stream.Stream<void> = heard(
  'calendar-changed',
  () => Option.some(undefined),
)

/** Sync's status each time it changes: a device connecting, syncing, pairing, a rename. */
export const syncStatusChanges: Stream.Stream<SyncStatus> = heard(
  'sync-status',
  Schema.decodeUnknownOption(SyncStatus),
)

export const loadSyncStatus = call(SyncStatus, () => commands.syncStatus())

/** Opens a pairing window for five minutes, closing one already open; the first device to pair
 *  closes it, and `syncStatusChanges` then lists it. */
export const startPairing = call(PairingOffer, () => commands.startPairing())

export const stopPairing = call(SyncStatus, () => commands.stopPairing())

/** Pairs with the device on this network showing `code` as typed, and takes its calendar with this
 *  device's own types and events copied in; `calendarChanges` then fires. */
export const joinByCode = (code: string) =>
  call(SyncStatus, () => commands.joinByCode(code))

/** As `joinByCode`, with what `scanPairingCode` read. */
export const joinByInvitation = (uri: string) =>
  call(SyncStatus, () => commands.joinByInvitation(uri))

/** Unpairs the device with this `DeviceStatus.id`; a session with it ends. */
export const unpairDevice = (id: string) =>
  call(SyncStatus, () => commands.unpair(id))

/** Names this device for its paired devices, from their next connection on. */
export const renameDevice = (name: string) =>
  call(SyncStatus, () => commands.renameDevice(name))

/** Asks to reach devices on the local network if nobody decided yet (Android 17+; call it before
 *  pairing), failing with Rust's refusal when caldr may not; the desktop always may. */
export const ensureLocalNetworkPermission = call(Schema.Null, () =>
  commands.ensureLocalNetworkPermission(),
)

const CameraPermission = Schema.Struct({ camera: Schema.Literal('granted') })
const Scanned = Schema.Struct({ content: Schema.String })

/** Phones (`SyncStatus.canScan`): asks for the camera, then scans the other device's pairing QR code
 *  full screen; what it holds, for `joinByInvitation`, or none when the person backed out
 *  (`cancelScan`). */
export const scanPairingCode: Effect.Effect<
  Option.Option<string>,
  string
> = Effect.tryPromise({
  try: () => invoke<unknown>('plugin:barcode-scanner|request_permissions'),
  catch: rejection => `Couldn't open the camera: ${String(rejection)}`,
}).pipe(
  Effect.flatMap(permission =>
    Schema.is(CameraPermission)(permission)
      ? Effect.tryPromise({
          try: () =>
            invoke<unknown>('plugin:barcode-scanner|scan', {
              formats: ['QR_CODE'],
              windowed: false,
            }),
          catch: String,
        }).pipe(
          Effect.map(scanned =>
            Option.some(Schema.is(Scanned)(scanned) ? scanned.content : ''),
          ),
          Effect.catch(rejection =>
            rejection === 'cancelled'
              ? Effect.succeed(Option.none<string>())
              : Effect.fail(`Couldn't scan the code: ${rejection}`),
          ),
        )
      : Effect.fail(
          "caldr may not use the camera: allow it in the phone's settings.",
        ),
  ),
)

/** Closes the camera `scanPairingCode` opened (the back button while scanning): the scan then
 *  answers none. A camera already closed is no loss, so a failure is ignored. */
export const cancelScan: Effect.Effect<void> = Effect.tryPromise(() =>
  invoke('plugin:barcode-scanner|cancel'),
).pipe(Effect.ignore)
