import { Array, Option, Schema } from 'effect'
import { AsyncData } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { EndInput, Repeat } from '../../../backend'
import * as LatestRequest from '../../../domain/latestRequest'
import { dateOf, timeOf } from '../time'
import { type Cases, type UpdateReturn } from './cases'
import { PreviewRepeat } from './command'
import {
  type Fields,
  type Model,
  type Open,
  PreviewData,
  Target,
} from './model'
import { whenOpen } from './panel'
import { isEndKept, isRepeatKept } from './patch'
import { endOf, repeatDateOf, repeatOf } from './repeat'

/** What the preview asks Rust: the repeat and end with the start as typed. An occurrence of a saved
 *  series counts from the series' own start, from that occurrence on, so its end and its cycle line
 *  up; a repeat after checking off has its one pending start where the panel shows it. */
const PreviewInput = Schema.Struct({
  repeat: Repeat,
  end: EndInput,
  firstDate: Schema.String,
  firstTime: Schema.String,
  from: Schema.NullOr(Schema.String),
})
type PreviewInput = typeof PreviewInput.Type

export const isSamePreviewInput = Schema.toEquivalence(
  Schema.Option(PreviewInput),
)

/** The repeat and end previewed: a saved occurrence's own, even parts the fields cannot show, where
 *  a save would keep them; the fields' otherwise. */
const repeatInputOf = (
  fields: Fields,
  target: Open['target'],
): Pick<PreviewInput, 'repeat' | 'end'> => {
  const repeat = repeatOf(fields.repeat, repeatDateOf(fields))
  const end = endOf(fields.repeat)
  return Target.guards.Existing(target)
    ? {
        repeat: isRepeatKept(target.original, fields)
          ? target.occurrence.repeat
          : repeat,
        end: isEndKept(target.original, fields)
          ? target.occurrence.repeatEnd
          : end,
      }
    : { repeat, end }
}

/** A kept repeat previews as saved; a changed one as the fields make it. */
export const previewInputOf = (
  fields: Fields,
  target: Open['target'],
): Option.Option<PreviewInput> =>
  fields.repeat.mode === 'none'
    ? Option.none()
    : Option.some({
        ...repeatInputOf(fields, target),
        ...(Target.guards.Existing(target) &&
        target.occurrence.series &&
        fields.repeat.mode !== 'afterCompleted'
          ? {
              firstDate: dateOf(target.occurrence.seriesStart),
              firstTime: timeOf(target.occurrence.seriesStart),
              from: target.occurrence.key,
            }
          : {
              firstDate: fields.date,
              firstTime: fields.kind === 'timed' ? fields.time : '00:00',
              from: null,
            }),
      })

/** Asks Rust for the preview of `fields` as request `request`, if they make one. */
export const askPreview = (
  fields: Fields,
  target: Open['target'],
  request: number,
) =>
  Array.fromOption(
    Option.map(previewInputOf(fields, target), input =>
      PreviewRepeat({ ...input, request }),
    ),
  )

/** Shows the preview's answer, if it answers the latest request. */
const settlePreview = (
  model: Model,
  request: number,
  preview: PreviewData,
): UpdateReturn =>
  LatestRequest.isLatest(model.lastPreviewRequest, request)
    ? whenOpen(model, open => ({
        model: modifyFields(model, {
          panel: () => modifyFields(open, { preview: () => preview }),
        }),
      }))
    : { model }

/** The repeat editor's preview, asked for once the fields rest. */
export const previewCases = (model: Model) =>
  ({
    CompletedWaitForPreviewPause: ({ request }) =>
      whenOpen(model, open =>
        LatestRequest.isLatest(model.lastPreviewRequest, request)
          ? {
              model,
              commands: askPreview(open.fields, open.target, request),
            }
          : { model },
      ),
    SucceededPreviewRepeat: ({ request, starts }) =>
      settlePreview(model, request, AsyncData.Success({ data: starts })),
    FailedPreviewRepeat: ({ request, reason }) =>
      settlePreview(model, request, AsyncData.Failure({ error: reason })),
  }) satisfies Partial<Cases>
