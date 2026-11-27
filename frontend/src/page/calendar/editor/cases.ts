import { type Update } from 'foldkit'

import { type Message, type OutMessage } from './message'
import { type Model } from './model'

export type UpdateReturn = Update.ReturnWithOutMessage<
  Model,
  Message,
  OutMessage
>
/** A change to the panel alone: it tells the page nothing. */
export type PanelReturn = Update.Return<Model, Message>

/** A handler for each Message, as `Message.match` takes them. Each concern's module handles its own
 *  Messages (`satisfies Partial<Cases>`) and `update` puts them together. */
export type Cases = {
  readonly [Tag in Message['_tag']]: (
    message: Extract<Message, { readonly _tag: Tag }>,
  ) => UpdateReturn
}
