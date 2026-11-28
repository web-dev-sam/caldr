import { Stream } from 'effect'
import { Subscription } from 'foldkit'

import { backupsChanges } from '../../backend'
import { Message } from './message'
import { type Model } from './model'

// SUBSCRIPTION

/** A copy of a backup kept on this device, while the page is shown: "Last copy" follows it. */
export const subscriptions = Subscription.make<Model, Message>()(() => ({
  changes: Subscription.persistentEntry(
    backupsChanges.pipe(Stream.map(() => Message.ChangedBackups())),
  ),
}))
