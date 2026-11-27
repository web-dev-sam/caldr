import { Effect, Schema } from 'effect'
import { Command, Dom } from 'foldkit'

import {
  cancelScan,
  ensureLocalNetworkPermission,
  joinByCode,
  joinByInvitation,
  loadSyncStatus,
  renameDevice,
  scanPairingCode,
  startPairing,
  stopPairing,
  unpairDevice,
} from '../../backend'
import { Message } from './message'

// COMMAND

export const pairButtonId = 'pair-new-device'
export const stopPairingButtonId = 'stop-pairing'
export const codeInputId = 'pairing-code'
export const renameButtonId = 'rename-device'
export const nameInputId = 'device-name'
export const confirmUnpairButtonId = 'confirm-unpair'

/** The Unpair button of the device `id`. */
export const unpairButtonId = (id: string): string => `unpair-${id}`

/** Android 17 on asks before caldr reaches the local network; pairing needs it. */
const withNetwork = <A>(
  then: Effect.Effect<A, string>,
): Effect.Effect<A, string> =>
  ensureLocalNetworkPermission.pipe(
    Effect.flatMap(allowed =>
      allowed
        ? then
        : Effect.fail(
            "caldr may not reach devices on this network: allow it in the phone's settings.",
          ),
    ),
  )

export const LoadSyncStatus = Command.define('LoadSyncStatus', {
  messages: [Message.SettledLoadSyncStatus],
  execute: loadSyncStatus.pipe(
    Effect.result,
    Effect.map(result => Message.SettledLoadSyncStatus({ result })),
  ),
})

export const StartPairing = Command.define('StartPairing', {
  args: { request: Schema.Number },
  messages: [Message.SucceededStartPairing, Message.FailedStartPairing],
  execute: ({ request }) =>
    withNetwork(startPairing).pipe(
      Effect.map(offer => Message.SucceededStartPairing({ request, offer })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedStartPairing({ request, reason })),
      ),
    ),
})

export const StopPairing = Command.define('StopPairing', {
  messages: [Message.SucceededStopPairing, Message.FailedStopPairing],
  execute: stopPairing.pipe(
    Effect.map(status => Message.SucceededStopPairing({ status })),
    Effect.catch(reason =>
      Effect.succeed(Message.FailedStopPairing({ reason })),
    ),
  ),
})

export const JoinByCode = Command.define('JoinByCode', {
  args: { code: Schema.String },
  messages: [Message.SucceededJoin, Message.FailedJoin],
  execute: ({ code }) =>
    withNetwork(joinByCode(code)).pipe(
      Effect.map(status => Message.SucceededJoin({ status })),
      Effect.catch(reason => Effect.succeed(Message.FailedJoin({ reason }))),
    ),
})

export const ScanPairingCode = Command.define('ScanPairingCode', {
  messages: [Message.SucceededScanPairingCode, Message.FailedScanPairingCode],
  execute: withNetwork(scanPairingCode).pipe(
    Effect.map(maybeUri => Message.SucceededScanPairingCode({ maybeUri })),
    Effect.catch(reason =>
      Effect.succeed(Message.FailedScanPairingCode({ reason })),
    ),
  ),
})

export const JoinByInvitation = Command.define('JoinByInvitation', {
  args: { uri: Schema.String },
  messages: [Message.SucceededJoin, Message.FailedJoin],
  execute: ({ uri }) =>
    joinByInvitation(uri).pipe(
      Effect.map(status => Message.SucceededJoin({ status })),
      Effect.catch(reason => Effect.succeed(Message.FailedJoin({ reason }))),
    ),
})

/** Closes the camera; the scan then answers none. */
export const CancelScan = Command.define('CancelScan', {
  messages: [Message.CompletedCancelScan],
  execute: cancelScan.pipe(Effect.as(Message.CompletedCancelScan())),
})

export const RenameDevice = Command.define('RenameDevice', {
  args: { name: Schema.String },
  messages: [Message.SucceededRename, Message.FailedRename],
  execute: ({ name }) =>
    renameDevice(name).pipe(
      Effect.map(status => Message.SucceededRename({ status })),
      Effect.catch(reason => Effect.succeed(Message.FailedRename({ reason }))),
    ),
})

export const UnpairDevice = Command.define('UnpairDevice', {
  args: { id: Schema.String },
  messages: [Message.SucceededUnpair, Message.FailedUnpair],
  execute: ({ id }) =>
    unpairDevice(id).pipe(
      Effect.map(status => Message.SucceededUnpair({ status })),
      Effect.catch(reason => Effect.succeed(Message.FailedUnpair({ reason }))),
    ),
})

/** Moves focus to the control that takes over from one that went: the field that opened, or the
 *  button back where the field or the question was. */
export const Focus = Command.define('Focus', {
  args: { elementId: Schema.String },
  messages: [Message.CompletedFocus],
  execute: ({ elementId }) =>
    Dom.focus(`#${elementId}`).pipe(
      Effect.ignore,
      Effect.as(Message.CompletedFocus()),
    ),
})
