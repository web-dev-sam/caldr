import { Stream } from 'effect'
import { Subscription } from 'foldkit'

import { droppedImportFiles } from '../../backend'
import { Message } from './message'
import { type Model } from './model'

// SUBSCRIPTION

/** Desktop: calendar files dropped on the window, on whichever page shows. */
export const subscriptions = Subscription.make<Model, Message>()(() => ({
  drops: Subscription.persistentEntry(
    droppedImportFiles.pipe(Stream.map(path => Message.DroppedFile({ path }))),
  ),
}))
