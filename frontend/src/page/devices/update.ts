import { Option, Result } from 'effect'
import { AsyncData, type Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { type SyncStatus } from '../../backend'
import * as LatestRequest from '../../domain/latestRequest'
import {
  CancelScan,
  Focus,
  JoinByCode,
  JoinByInvitation,
  LoadSyncStatus,
  RenameDevice,
  ScanPairingCode,
  StartPairing,
  StopPairing,
  UnpairDevice,
  confirmUnpairButtonId,
  nameInputId,
  pairADeviceButtonId,
  pairButtonId,
  renameButtonId,
  stopPairingButtonId,
  unpairButtonId,
} from './command'
import { Message } from './message'
import { Join, type Model, Offer, Rename, StatusData, Unpair } from './model'
import { knownIds, pairedSince } from './status'

export type UpdateReturn = Update.Return<Model, Message>

// INIT

/** Asks Rust for sync's status as the app starts: the top bar shows it on every page. */
export const init = (): UpdateReturn => ({
  model: {
    status: StatusData.Loading(),
    maybeNow: Option.none(),
    isPairOpen: false,
    offer: Offer.Closed(),
    lastOfferRequest: LatestRequest.none,
    code: '',
    join: Join.Idle(),
    rename: Rename.Idle(),
    unpair: Unpair.None(),
  },
  commands: [LoadSyncStatus()],
})

/** Whether a code is shown or on its way. */
const isOffering = (offer: Offer): boolean =>
  Offer.guards.Opening(offer) || Offer.guards.Shown(offer)

/** The code is put away: an answer still on its way for it is dropped, and Rust stops pairing. */
const stopOffer = (model: Model): UpdateReturn => ({
  model: modifyFields(model, {
    offer: () => Offer.Closed(),
    lastOfferRequest: LatestRequest.next,
  }),
  commands: [StopPairing()],
})

/** The page is left: a code shown stops, the camera closes, and what the page said or asked goes. */
export const left = (model: Model): UpdateReturn => {
  const reset = modifyFields(model, {
    code: () => '',
    isPairOpen: () => false,
    join: () => Join.Idle(),
    rename: () => Rename.Idle(),
    unpair: () => Unpair.None(),
  })
  const scanCancels = Join.guards.Scanning(model.join) ? [CancelScan()] : []
  if (isOffering(model.offer)) {
    const stopped = stopOffer(reset)
    return {
      model: stopped.model,
      commands: [...(stopped.commands ?? []), ...scanCancels],
    }
  }
  return {
    model: modifyFields(reset, { offer: () => Offer.Closed() }),
    commands: scanCancels,
  }
}

/** The ways to pair put away: a code shown stops, the camera closes, and what was typed goes. A
 *  join on its way still lands: the device it joined shows in the list. */
const closePair = (model: Model): UpdateReturn => {
  const closed = modifyFields(model, {
    isPairOpen: () => false,
    code: () => '',
    join: join => (Join.guards.Joining(join) ? join : Join.Idle()),
  })
  const scanCancels = Join.guards.Scanning(model.join) ? [CancelScan()] : []
  const stopped = isOffering(model.offer)
    ? stopOffer(closed)
    : { model: modifyFields(closed, { offer: () => Offer.Closed() }) }
  return {
    model: stopped.model,
    commands: [...(stopped.commands ?? []), ...scanCancels],
  }
}

/** Sync's status as Rust now says: a code shown that Rust closed says whether a device paired with
 *  it. */
const withStatus = (model: Model, status: SyncStatus): Model =>
  modifyFields(model, {
    status: () => StatusData.Success({ data: status }),
    offer: offer =>
      Offer.guards.Shown(offer) && !status.pairing
        ? Option.match(pairedSince(offer.known, status), {
            onNone: () => Offer.Expired(),
            onSome: device => Offer.Paired({ name: device.name }),
          })
        : offer,
  })

/** The code shown closed by itself (a device paired with it, or its time ran out): focus goes to
 *  the way to show another, as after Stop. */
const focusIfClosed = (before: Model, after: Model): UpdateReturn =>
  Offer.guards.Shown(before.offer) && !Offer.guards.Shown(after.offer)
    ? focus(after, pairButtonId)
    : { model: after }

const focus = (model: Model, elementId: string): UpdateReturn => ({
  model,
  commands: [Focus({ elementId })],
})

const cancelRename = (model: Model): UpdateReturn =>
  focus(modifyFields(model, { rename: () => Rename.Idle() }), renameButtonId)

const cancelUnpair = (model: Model, id: string): UpdateReturn =>
  focus(
    modifyFields(model, { unpair: () => Unpair.None() }),
    unpairButtonId(id),
  )

/** Escape puts away the innermost thing open: the unpair question, the rename field, the camera,
 *  then the code shown. */
const escape = (model: Model): UpdateReturn => {
  if (
    Unpair.guards.Confirming(model.unpair) ||
    Unpair.guards.Failed(model.unpair)
  ) {
    return cancelUnpair(model, model.unpair.id)
  }
  if (
    Rename.guards.Editing(model.rename) ||
    Rename.guards.Failed(model.rename)
  ) {
    return cancelRename(model)
  }
  if (Join.guards.Scanning(model.join)) {
    return { model, commands: [CancelScan()] }
  }
  if (isOffering(model.offer)) {
    const stopped = stopOffer(model)
    return {
      model: stopped.model,
      commands: [
        ...(stopped.commands ?? []),
        Focus({ elementId: pairButtonId }),
      ],
    }
  }
  if (model.isPairOpen) {
    const closed = closePair(model)
    return {
      model: closed.model,
      commands: [
        ...(closed.commands ?? []),
        Focus({ elementId: pairADeviceButtonId }),
      ],
    }
  }
  return { model }
}

const isJoining = (join: Join): boolean =>
  Join.guards.Joining(join) || Join.guards.Scanning(join)

/** The name typed, while the field is open. */
const typedName = (rename: Rename): Option.Option<string> =>
  Rename.guards.Editing(rename) || Rename.guards.Failed(rename)
    ? Option.some(rename.name)
    : Option.none()

// UPDATE

export const update = (model: Model, message: Message): UpdateReturn =>
  Message.match<UpdateReturn>(message, {
    SettledLoadSyncStatus: ({ result }) =>
      Result.match(result, {
        onSuccess: status => ({ model: withStatus(model, status) }),
        onFailure: error => ({
          model: modifyFields(model, {
            status: () => StatusData.Failure({ error }),
          }),
        }),
      }),

    ClickedRetryLoadSyncStatus: () => ({
      model: modifyFields(model, { status: () => StatusData.Loading() }),
      commands: [LoadSyncStatus()],
    }),

    ChangedSyncStatus: ({ status }) =>
      focusIfClosed(model, withStatus(model, status)),

    // NOTE: Rust closes the code by itself at `closesAt`, without a status of its own.
    Ticked: ({ now }) =>
      focusIfClosed(
        model,
        modifyFields(model, {
          maybeNow: () => Option.some(now),
          offer: offer =>
            Offer.guards.Shown(offer) && now >= Date.parse(offer.offer.closesAt)
              ? Offer.Expired()
              : offer,
        }),
      ),

    PressedEscape: () => escape(model),

    ClickedPairADevice: () =>
      model.isPairOpen
        ? closePair(model)
        : { model: modifyFields(model, { isPairOpen: () => true }) },

    ClickedPairNewDevice: () => {
      if (Offer.guards.Opening(model.offer)) {
        return { model }
      }
      const request = LatestRequest.next(model.lastOfferRequest)
      return {
        model: modifyFields(model, {
          offer: () => Offer.Opening({ request, known: knownIds(model) }),
          lastOfferRequest: () => request,
        }),
        commands: [StartPairing({ request })],
      }
    },

    // NOTE: a code Rust opened after the person stopped it is closed again; one replaced by a newer
    // start is already closed.
    SucceededStartPairing: ({ request, offer }) => {
      const opening = model.offer
      if (LatestRequest.isLatest(model.lastOfferRequest, request)) {
        return Offer.guards.Opening(opening)
          ? focus(
              modifyFields(model, {
                offer: () => Offer.Shown({ offer, known: opening.known }),
              }),
              stopPairingButtonId,
            )
          : { model }
      }
      return isOffering(model.offer)
        ? { model }
        : { model, commands: [StopPairing()] }
    },

    FailedStartPairing: ({ request, reason }) => ({
      model:
        LatestRequest.isLatest(model.lastOfferRequest, request) &&
        Offer.guards.Opening(model.offer)
          ? modifyFields(model, { offer: () => Offer.Failed({ reason }) })
          : model,
    }),

    ClickedStopPairing: () => {
      const stopped = stopOffer(model)
      return {
        model: stopped.model,
        commands: [
          ...(stopped.commands ?? []),
          Focus({ elementId: pairButtonId }),
        ],
      }
    },

    SucceededStopPairing: ({ status }) => ({
      model: withStatus(model, status),
    }),

    // NOTE: a failure for a stop overtaken by a new start leaves the new code alone.
    FailedStopPairing: ({ reason }) => ({
      model: Offer.guards.Closed(model.offer)
        ? modifyFields(model, { offer: () => Offer.Failed({ reason }) })
        : model,
    }),

    UpdatedCode: ({ value }) => ({
      model: modifyFields(model, {
        code: () => value,
        join: join =>
          Join.guards.Failed(join) || Join.guards.Joined(join)
            ? Join.Idle()
            : join,
      }),
    }),

    SubmittedJoin: () =>
      isJoining(model.join)
        ? { model }
        : {
            model: modifyFields(model, {
              join: () => Join.Joining({ known: knownIds(model) }),
            }),
            commands: [JoinByCode({ code: model.code })],
          },

    ClickedScanCode: () =>
      isJoining(model.join)
        ? { model }
        : {
            model: modifyFields(model, {
              join: () => Join.Scanning({ known: knownIds(model) }),
            }),
            commands: [ScanPairingCode()],
          },

    // NOTE: a scan that answers after the page was left joins nothing.
    SucceededScanPairingCode: ({ maybeUri }) => {
      const scanning = model.join
      return Join.guards.Scanning(scanning)
        ? Option.match(maybeUri, {
            onNone: () => ({
              model: modifyFields(model, { join: () => Join.Idle() }),
            }),
            onSome: uri => ({
              model: modifyFields(model, {
                join: () => Join.Joining({ known: scanning.known }),
              }),
              commands: [JoinByInvitation({ uri })],
            }),
          })
        : { model }
    },

    FailedScanPairingCode: ({ reason }) => ({
      model: Join.guards.Scanning(model.join)
        ? modifyFields(model, { join: () => Join.Failed({ reason }) })
        : model,
    }),

    SucceededJoin: ({ status }) => ({
      model: modifyFields(withStatus(model, status), {
        code: () => '',
        join: join =>
          Join.guards.Joining(join)
            ? Join.Joined({
                name: Option.match(pairedSince(join.known, status), {
                  onNone: () => 'the other device',
                  onSome: device => device.name,
                }),
              })
            : join,
      }),
    }),

    FailedJoin: ({ reason }) => ({
      model: Join.guards.Joining(model.join)
        ? modifyFields(model, { join: () => Join.Failed({ reason }) })
        : model,
    }),

    CompletedCancelScan: () => ({ model }),

    ClickedRename: () =>
      Option.match(AsyncData.getData(model.status), {
        onNone: () => ({ model }),
        onSome: status =>
          focus(
            modifyFields(model, {
              rename: () => Rename.Editing({ name: status.name }),
            }),
            nameInputId,
          ),
      }),

    UpdatedName: ({ value }) => ({
      model: Option.isSome(typedName(model.rename))
        ? modifyFields(model, { rename: () => Rename.Editing({ name: value }) })
        : model,
    }),

    SubmittedRename: () =>
      Option.match(typedName(model.rename), {
        onNone: () => ({ model }),
        onSome: name => ({
          model: modifyFields(model, { rename: () => Rename.Saving({ name }) }),
          commands: [RenameDevice({ name })],
        }),
      }),

    ClickedCancelRename: () => cancelRename(model),

    SucceededRename: ({ status }) => cancelRename(withStatus(model, status)),

    FailedRename: ({ reason }) => {
      const { rename } = model
      return {
        model: Rename.guards.Saving(rename)
          ? modifyFields(model, {
              rename: () => Rename.Failed({ name: rename.name, reason }),
            })
          : model,
      }
    },

    ClickedUnpair: ({ id }) =>
      Unpair.guards.Unpairing(model.unpair)
        ? { model }
        : focus(
            modifyFields(model, { unpair: () => Unpair.Confirming({ id }) }),
            confirmUnpairButtonId,
          ),

    ClickedConfirmUnpair: () => {
      const { unpair } = model
      return Unpair.guards.Confirming(unpair) || Unpair.guards.Failed(unpair)
        ? {
            model: modifyFields(model, {
              unpair: () => Unpair.Unpairing({ id: unpair.id }),
            }),
            commands: [UnpairDevice({ id: unpair.id })],
          }
        : { model }
    },

    ClickedCancelUnpair: () =>
      Unpair.guards.Confirming(model.unpair) ||
      Unpair.guards.Failed(model.unpair)
        ? cancelUnpair(model, model.unpair.id)
        : { model },

    // NOTE: the device's row is gone with it; focus goes to the way to pair one again.
    SucceededUnpair: ({ status }) =>
      focus(
        modifyFields(withStatus(model, status), {
          unpair: () => Unpair.None(),
        }),
        pairADeviceButtonId,
      ),

    FailedUnpair: ({ reason }) => {
      const { unpair } = model
      return {
        model: Unpair.guards.Unpairing(unpair)
          ? modifyFields(model, {
              unpair: () => Unpair.Failed({ id: unpair.id, reason }),
            })
          : model,
      }
    },

    CompletedFocus: () => ({ model }),
  })
