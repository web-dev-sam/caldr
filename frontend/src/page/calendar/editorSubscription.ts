import { Option } from 'effect'
import { Subscription } from 'foldkit'

import * as Editor from './editor'
import { Message } from './message'
import { type Model } from './model'

// SUBSCRIPTION

/** The editor panel's own subscriptions, in the page's terms. */
export const editorSubscriptions = Subscription.lift(Editor.subscriptions)<
  Model,
  Message
>({
  read: model => Option.some(model.editor),
  toParentMessage: message => Message.GotEditorMessage({ message }),
})
