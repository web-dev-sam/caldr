import { Option, Redacted } from 'effect'
import { type Html, type HtmlBuilder } from 'foldkit/html'
import { FileKey, FileUp } from 'lucide'

import { button } from '@/components/ui/button'
import { inputClass, inputLabelClass } from '@/components/ui/input'
import { icon } from '@/lib/icons'
import { cn } from '@/lib/utils'
import { Textarea } from '@foldkit/ui'

import { type BackupPreview } from '../../backend'
import { refusalClass, sectionHeadingClass } from './classes'
import {
  chooseBackupFileButtonId,
  keyInputId,
  previewHeadingId,
} from './command'
import { Message } from './message'
import { KeyStep, PreviewStep, Restore, isKeyBusy } from './model'
import { counted, madeAtText } from './state'

const restoreHeadingId = 'restore-heading'

const keyRefusalId = 'restore-key-refusal'

/** Restoring a backup: pick the file, give the key, see what it holds, choose how. */
export const restoreView = (restore: Restore, h: HtmlBuilder<Message>): Html =>
  h.section(
    [h.AriaLabelledBy(restoreHeadingId), h.Class('flex flex-col gap-3')],
    [
      h.h2([h.Id(restoreHeadingId), h.Class(sectionHeadingClass)], ['Restore']),
      Restore.match<Html>(restore, {
        Idle: () => chooseView(false, h),
        Choosing: () => chooseView(true, h),
        Failed: ({ reason }) =>
          h.div(
            [h.Class('flex flex-col gap-3')],
            [
              chooseView(false, h),
              h.p([h.Role('alert'), h.Class(refusalClass)], [reason]),
            ],
          ),
        Keying: ({ keyText, step }) => keyingView(keyText, step, h),
        Previewing: ({ preview, step }) => previewView(preview, step, h),
        Restored: ({ mode, types, events }) =>
          h.div(
            [h.Class('flex flex-col gap-3')],
            [
              h.p(
                [h.Role('status'), h.Class('text-sm')],
                [
                  mode === 'startFrom'
                    ? `The calendar now holds this backup: ${counted(types, 'calendar')}, ${counted(events, 'event')}.`
                    : types + events === 0
                      ? 'Nothing was missing: the calendar has everything this backup holds.'
                      : `Brought back ${counted(types, 'calendar')} and ${counted(events, 'event')}.`,
                ],
              ),
              chooseView(false, h),
            ],
          ),
      }),
    ],
  )

const chooseView = (isChoosing: boolean, h: HtmlBuilder<Message>): Html =>
  h.div(
    [h.Class('flex flex-col items-start gap-3')],
    [
      h.p(
        [h.Class('text-sm')],
        [
          'Bring back events from a caldr backup file (.age), with the backup key.',
        ],
      ),
      button(
        {
          onClick: Message.ClickedChooseBackupFile(),
          variant: 'outline',
          isDisabled: isChoosing,
          attributes: [h.Id(chooseBackupFileButtonId)],
        },
        [icon(h, FileUp), 'Choose a backup file…'],
        h,
      ),
    ],
  )

/** The key for the picked backup: the 24 words in any spacing or numbering, or a key file's text.
 *  Read-only while it is in use, so what opened is what restores. */
const keyingView = (
  keyText: Redacted.Redacted<string>,
  step: KeyStep,
  h: HtmlBuilder<Message>,
): Html => {
  const isBusy = isKeyBusy(step)
  return h.form(
    [
      h.AriaLabel('Backup key'),
      h.Class('flex flex-col gap-3'),
      h.Novalidate(true),
      h.OnSubmit(Message.SubmittedKey()),
    ],
    [
      Textarea.view(
        {
          id: keyInputId,
          rows: 4,
          value: Redacted.value(keyText),
          isReadOnly: isBusy,
          isInvalid: KeyStep.guards.Failed(step),
          onInput: value =>
            Message.UpdatedKeyText({ value: Redacted.make(value) }),
          toView: attributes =>
            h.div(
              [h.Class('flex flex-col gap-1.5')],
              [
                h.label(
                  [...attributes.label, h.Class(inputLabelClass)],
                  ['Backup key: the 24 words, or load the key file'],
                ),
                h.textarea([
                  ...attributes.textarea,
                  h.Spellcheck(false),
                  h.Autocomplete('off'),
                  h.Autocapitalize('none'),
                  ...(KeyStep.guards.Failed(step)
                    ? [h.AriaDescribedBy(keyRefusalId)]
                    : []),
                  h.Class(cn(inputClass, 'h-auto resize-y py-1.5 font-mono')),
                ]),
                KeyStep.guards.Failed(step)
                  ? h.p(
                      [
                        h.Id(keyRefusalId),
                        h.Role('alert'),
                        h.Class(refusalClass),
                      ],
                      [step.reason],
                    )
                  : h.empty,
              ],
            ),
        },
        h,
      ),
      h.div(
        [h.Class('flex flex-wrap gap-2')],
        [
          button(
            { type: 'submit', isDisabled: isBusy },
            KeyStep.guards.Opening(step) ? 'Opening…' : 'Open the backup',
            h,
          ),
          button(
            {
              onClick: Message.ClickedLoadKeyFile(),
              variant: 'outline',
              isDisabled: isBusy,
            },
            [icon(h, FileKey), 'Load key file…'],
            h,
          ),
          button(
            { onClick: Message.ClickedCancelRestore(), variant: 'ghost' },
            'Cancel',
            h,
          ),
        ],
      ),
    ],
  )
}

/** What the backup holds, and the ways to restore it, one plain sentence each. "Start from this
 *  backup" only on an empty calendar, as Rust said. */
const previewView = (
  preview: BackupPreview,
  step: PreviewStep,
  h: HtmlBuilder<Message>,
): Html => {
  const isRestoring = PreviewStep.guards.Restoring(step)
  const option = (
    mode: 'bringBack' | 'startFrom',
    label: string,
    sentence: string,
  ) =>
    h.div(
      [h.Class('flex flex-col items-start gap-1')],
      [
        button(
          {
            onClick: Message.ClickedRestore({ mode }),
            variant: mode === 'bringBack' ? 'default' : 'outline',
            isDisabled: isRestoring,
          },
          label,
          h,
        ),
        h.p([h.Class('text-sm text-muted-foreground')], [sentence]),
      ],
    )
  return h.div(
    [h.Class('flex flex-col gap-4')],
    [
      h.div(
        [h.Class('flex flex-col gap-1')],
        [
          h.h3(
            [
              h.Id(previewHeadingId),
              h.Tabindex(-1),
              h.Class('text-sm font-medium outline-none'),
            ],
            [
              Option.match(Option.fromNullishOr(preview.madeAt), {
                onNone: () => 'This backup',
                onSome: at => `Backup of ${madeAtText(at)}`,
              }),
            ],
          ),
          h.p(
            [h.Class('text-sm')],
            [
              `${counted(preview.types, 'calendar')}, ${counted(preview.events, 'event')}.`,
            ],
          ),
        ],
      ),
      option(
        'bringBack',
        "Bring back what's missing",
        'Adds back what the backup has and the calendar lacks, on every device; events changed since stay as they are.',
      ),
      preview.calendarEmpty
        ? option(
            'startFrom',
            'Start from this backup',
            'Takes the whole backup as this calendar: for an empty calendar after losing a device.',
          )
        : h.empty,
      PreviewStep.guards.Failed(step)
        ? h.p([h.Role('alert'), h.Class(refusalClass)], [step.reason])
        : h.empty,
      button(
        {
          onClick: Message.ClickedCancelRestore(),
          isDisabled: isRestoring,
          variant: 'ghost',
          className: 'self-start',
        },
        'Cancel',
        h,
      ),
    ],
  )
}
