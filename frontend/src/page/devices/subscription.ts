import { Clock, Duration, Effect, Option, Schema, Stream } from 'effect'
import { Dom, Subscription } from 'foldkit'

import { syncStatusChanges } from '../../backend'
import { Message } from './message'
import { Join, type Model, Offer, Rename, Unpair } from './model'

// SUBSCRIPTION

/** Sync's status as it changes, on every page (the top bar shows it). The clock, each second while a
 *  code counts down, each half minute otherwise for "last synced 5 min ago". Escape while the page
 *  has something open to put away. */
export const subscriptions = Subscription.make<Model, Message>()(entry => ({
  status: Subscription.persistentEntry(
    syncStatusChanges.pipe(
      Stream.map(status => Message.ChangedSyncStatus({ status })),
    ),
  ),

  clock: entry(
    { isCounting: Schema.Boolean },
    {
      modelToDependencies: model => ({
        isCounting: Offer.guards.Shown(model.offer),
      }),
      dependenciesToStream: ({ isCounting }) =>
        Stream.tick(Duration.seconds(isCounting ? 1 : 30)).pipe(
          Stream.mapEffect(() => Clock.currentTimeMillis),
          Stream.map(now => Message.Ticked({ now })),
        ),
    },
  ),

  escape: entry(
    { isOpen: Schema.Boolean },
    {
      modelToDependencies: model => ({
        isOpen:
          model.isPairOpen ||
          Unpair.guards.Confirming(model.unpair) ||
          Unpair.guards.Failed(model.unpair) ||
          Rename.guards.Editing(model.rename) ||
          Rename.guards.Failed(model.rename) ||
          Join.guards.Scanning(model.join) ||
          Offer.guards.Opening(model.offer) ||
          Offer.guards.Shown(model.offer),
      }),
      dependenciesToStream: ({ isOpen }) =>
        Stream.when(
          Dom.streamFromEventFilterMapPreventDefault({
            target: document,
            type: 'keydown',
            filterMapEvent: event =>
              event.key === 'Escape'
                ? Option.some(Message.PressedEscape())
                : Option.none(),
          }),
          Effect.sync(() => isOpen),
        ),
    },
  ),
}))
