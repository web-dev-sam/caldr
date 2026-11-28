import { Schema } from 'effect'
import { defineMessageUnion } from 'foldkit/message'

import { PairingOffer, SyncStatus } from '../../backend'

// MESSAGE

export const Message = defineMessageUnion({
  SettledLoadSyncStatus: { result: Schema.Result(SyncStatus, Schema.String) },
  ClickedRetryLoadSyncStatus: {},
  /** Sync's status changed: a device connected, synced, paired or went away. */
  ChangedSyncStatus: { status: SyncStatus },
  /** The clock, in milliseconds since 1970: each second while a code shows, each half minute
   *  otherwise. */
  Ticked: { now: Schema.Number },
  /** Escape: puts away the innermost of the unpair question, the rename field, the camera, the
   *  code shown and the ways to pair. */
  PressedEscape: {},
  /** "Pair a device": opens the ways to pair, or puts them away (a code shown stops). */
  ClickedPairADevice: {},

  ClickedPairNewDevice: {},
  SucceededStartPairing: { request: Schema.Number, offer: PairingOffer },
  FailedStartPairing: { request: Schema.Number, reason: Schema.String },
  ClickedStopPairing: {},
  SucceededStopPairing: { status: SyncStatus },
  FailedStopPairing: { reason: Schema.String },

  UpdatedCode: { value: Schema.String },
  SubmittedJoin: {},
  ClickedScanCode: {},
  /** What the camera read, or none when the person backed out. */
  SucceededScanPairingCode: { maybeUri: Schema.Option(Schema.String) },
  FailedScanPairingCode: { reason: Schema.String },
  SucceededJoin: { status: SyncStatus },
  FailedJoin: { reason: Schema.String },
  CompletedCancelScan: {},

  ClickedRename: {},
  UpdatedName: { value: Schema.String },
  SubmittedRename: {},
  ClickedCancelRename: {},
  SucceededRename: { status: SyncStatus },
  FailedRename: { reason: Schema.String },

  ClickedUnpair: { id: Schema.String },
  ClickedConfirmUnpair: {},
  ClickedCancelUnpair: {},
  SucceededUnpair: { status: SyncStatus },
  FailedUnpair: { reason: Schema.String },

  CompletedFocus: {},
})
export type Message = typeof Message.Type
