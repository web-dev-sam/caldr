import { type Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import * as LatestRequest from '../../domain/latestRequest'
import { LoadBackupStatus } from './command'
import { type Message, type OutMessage } from './message'
import { type Model } from './model'

export type UpdateReturn = Update.ReturnWithOutMessage<
  Model,
  Message,
  OutMessage
>

/** A handler for each Message, as `Message.match` takes them. A concern's module handles its own
 *  Messages (`satisfies Partial<Cases>`) and `update` puts them together. */
export type Cases = {
  readonly [Tag in Message['_tag']]: (
    message: Extract<Message, { readonly _tag: Tag }>,
  ) => UpdateReturn
}

/** Asks Rust for the backups again, as the latest status request. */
export const load = (model: Model): Update.Return<Model, Message> => {
  const request = LatestRequest.next(model.statusRequest)
  return {
    model: modifyFields(model, { statusRequest: () => request }),
    commands: [LoadBackupStatus({ request })],
  }
}
