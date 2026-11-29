import { Array } from 'effect'
import { type Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import * as LatestRequest from '../../../domain/latestRequest'
import { LoadHiddenTypes } from '../command'
import { type Message } from '../message'
import { type Model } from '../model'

/** Asks Rust which types this device hides; an answer to a read or change sent before is dropped. */
export const reloadHiddenTypes = (
  model: Model,
): Update.Return<Model, Message> => {
  const request = LatestRequest.next(model.hiddenRequest)
  return {
    model: modifyFields(model, { hiddenRequest: () => request }),
    commands: [LoadHiddenTypes({ request })],
  }
}

/** After an event is saved: a new event shows its type again if this device hid it (Rust does that
 *  as it saves), so while any type is hidden the hidden types are read again. */
export const rereadHiddenTypesAfterSave = (
  model: Model,
): Update.Return<Model, Message> =>
  Array.isReadonlyArrayEmpty(model.hiddenTypes)
    ? { model }
    : reloadHiddenTypes(model)
