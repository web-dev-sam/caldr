import { Option, Result } from 'effect'
import { type Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import * as LatestRequest from '../../../domain/latestRequest'
import { LayOutDraft } from '../command'
import { draftAskOf } from '../draft'
import { type Message } from '../message'
import { type Model, isSameDraftAsk, noDraftLayout } from '../model'
import { type Cases } from './cases'

/** Asks Rust to lay the open draft out again once what it was laid out for changed: it appeared,
 *  moved, the grid on screen changed or was read again after a save. A drag making a new event asks
 *  nothing until it is let go. With no draft left, its layout goes, and an answer still on its way
 *  is stale. */
export const askDraftLayout = (model: Model): Update.Return<Model, Message> => {
  const maybeAsk = draftAskOf(model)
  if (isSameDraftAsk(maybeAsk, model.draftLayout.maybeAsked)) {
    return { model }
  }
  return Option.match(maybeAsk, {
    onNone: () => ({
      model: modifyFields(model, {
        draftLayout: layout =>
          modifyFields(noDraftLayout, {
            request: () => LatestRequest.next(layout.request),
          }),
      }),
    }),
    onSome: ask => {
      const request = LatestRequest.next(model.draftLayout.request)
      return {
        model: modifyFields(model, {
          draftLayout: layout =>
            modifyFields(layout, {
              maybeAsked: () => Option.some(ask),
              request: () => request,
            }),
        }),
        commands: [LayOutDraft({ ask, request })],
      }
    },
  })
}

export const draftLayoutCases = (model: Model) =>
  ({
    // NOTE: a draft Rust cannot read (a time half typed) keeps the last layout, as does an answer
    // overtaken by a later request.
    SettledLayOutDraft: ({ request, result }) =>
      LatestRequest.isLatest(model.draftLayout.request, request) &&
      Result.isSuccess(result)
        ? {
            model: modifyFields(model, {
              draftLayout: layout =>
                modifyFields(layout, {
                  maybeLaid: () => Option.some(result.success),
                }),
            }),
          }
        : { model },
  }) satisfies Partial<Cases>
