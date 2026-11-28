import { Schema } from 'effect'
import { AsyncData } from 'foldkit'
import { defineTaggedUnion } from 'foldkit/schema'

import { PairingOffer, SyncStatus } from '../../backend'

// MODEL

export const StatusData = AsyncData.Schema(SyncStatus, Schema.String)

/** Pairing a new device: this device shows a code until a device pairs, it is stopped, or it closes.
 *  `request` numbers the start, so an answer to one stopped or started again since is dropped;
 *  `known` lists the devices paired before, so the one that pairs is told apart. */
export const Offer = defineTaggedUnion({
  Closed: {},
  Opening: { request: Schema.Number, known: Schema.Array(Schema.String) },
  Shown: { offer: PairingOffer, known: Schema.Array(Schema.String) },
  /** A device paired with the code shown: its name, said until the next offer. */
  Paired: { name: Schema.String },
  Expired: {},
  Failed: { reason: Schema.String },
})
export type Offer = typeof Offer.Type

/** Joining another device's group: by the code typed, or (phones) by its QR code scanned. `known`
 *  lists the devices paired before, so the one joined is told apart. */
export const Join = defineTaggedUnion({
  Idle: {},
  Scanning: { known: Schema.Array(Schema.String) },
  Joining: { known: Schema.Array(Schema.String) },
  Joined: { name: Schema.String },
  Failed: { reason: Schema.String },
})
export type Join = typeof Join.Type

/** This device's name, as typed in its field while it is renamed. */
export const Rename = defineTaggedUnion({
  Idle: {},
  Editing: { name: Schema.String },
  Saving: { name: Schema.String },
  Failed: { name: Schema.String, reason: Schema.String },
})
export type Rename = typeof Rename.Type

/** Unpairing the device `id`: asked first, since only pairing again undoes it. */
export const Unpair = defineTaggedUnion({
  None: {},
  Confirming: { id: Schema.String },
  Unpairing: { id: Schema.String },
  Failed: { id: Schema.String, reason: Schema.String },
})
export type Unpair = typeof Unpair.Type

/** Kept for as long as the app runs: the top bar's sync indicator reads it on every page. */
export const Model = Schema.Struct({
  status: StatusData.schema,
  /** Milliseconds since 1970, as last read: for "5 min ago" and the code's countdown. */
  maybeNow: Schema.Option(Schema.Number),
  /** The ways to pair (show a code, enter one, scan one) are open under "Pair a device". */
  isPairOpen: Schema.Boolean,
  offer: Offer,
  lastOfferRequest: Schema.Number,
  /** The code as typed, spaces and all: Rust reads it. */
  code: Schema.String,
  join: Join,
  rename: Rename,
  unpair: Unpair,
})
export type Model = typeof Model.Type
