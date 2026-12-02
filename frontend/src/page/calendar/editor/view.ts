import { Array, Equal, Option } from 'effect'
import { Submodel } from 'foldkit'
import { Html, HtmlBuilder } from 'foldkit/html'

import { pressOnDown } from '@/components/pressOnDown'
import * as TimePicker from '@/components/timePicker'
import { button } from '@/components/ui/button'
import {
  input,
  inputClass,
  inputLabelClass,
  inputWrapperClass,
} from '@/components/ui/input'
import { cn } from '@/lib/utils'
import { Textarea } from '@foldkit/ui'

import { type OccurrenceWeather, type Type } from '../../../backend'
import { defaultLeadOf } from '../reminder'
import { scopeChoiceView } from '../view/scopeChoice'
import {
  deleteButtonId,
  durationFieldId,
  eventPanelId,
  saveButtonId,
  scopeChoiceId,
  timeFieldId,
  titleInputId,
} from './command'
import { clockDial, lengthDial, toPanelMessage } from './controls'
import { linksIn } from './links'
import { locationView, refusalView } from './locationView'
import { Message } from './message'
import {
  type Fields,
  type Model,
  type Open,
  Panel,
  Saving,
  Target,
} from './model'
import { reminderView } from './reminderView'
import { repeatView } from './repeatView'
import { weatherView } from './weatherView'

// VIEW

export type ViewInputs = Readonly<{
  types: ReadonlyArray<Type>
  homeZone: string
  /** Pixels of the window's bottom under the on-screen keyboard; the bottom sheet sits above them. */
  keyboardInset: number
  /** The forecast for the saved event open in the panel, if Rust gave it one. */
  maybeWeather: Option.Option<OccurrenceWeather>
}>

/** Every field in one panel, never a second screen: on the right on a wide window, a bottom sheet on a
 *  narrow one. Escape anywhere in it discards the draft or the changes. The fields are not checked here
 *  (`Novalidate`): Rust reads them on save and its refusal is shown. */
export const view = Submodel.defineView<Model, Message, ViewInputs>(
  (model, inputs, h) =>
    Panel.match(model.panel, {
      Closed: () => h.empty,
      Open: open => panelView(open, inputs, h),
    }),
)

const refusalId = 'event-refusal'
const headingId = 'event-panel-heading'

const panelView = (
  open: Open,
  inputs: ViewInputs,
  h: HtmlBuilder<Message>,
): Html => {
  const { fields } = open
  const maybeTypeDefault = Option.flatMap(
    Option.flatMap(fields.maybeTypeId, typeId =>
      Array.findFirst(inputs.types, type => Equal.equals(type.id, typeId)),
    ),
    defaultLeadOf,
  )
  const isNew = Target.guards.New(open.target)
  const heading = isNew ? 'New event' : 'Edit event'
  const maybeRefusal = Saving.guards.Failed(open.saving)
    ? Option.some(open.saving.reason)
    : Option.none()
  return h.div(
    [
      h.Id(eventPanelId),
      // NOTE: a phone's sheet takes focus here when it opens a saved event; a group, not a second
      // landmark beside the form, so TalkBack names what it landed on.
      h.Role('group'),
      h.AriaLabelledBy(headingId),
      h.Tabindex(-1),
      // NOTE: on a phone at most 80 % of the screen, so a strip of the grid stays above the sheet for
      // a finger's tap that puts an unchanged sheet away, below the phone's larger top bar and day
      // header.
      h.Class(
        'fixed inset-x-0 bottom-(--keyboard) z-30 max-h-[calc(85dvh-var(--keyboard))] phone:max-h-[calc(80dvh-var(--keyboard))] scroll-pb-[calc(7lh+max(0px,var(--safe-bottom)-var(--keyboard)))] overflow-y-auto rounded-t-2xl bg-card p-4 pr-[calc(1rem+var(--safe-right))] pb-0 pl-[calc(1rem+var(--safe-left))] shadow-2xl outline-none sm:static sm:z-auto sm:h-full sm:max-h-none sm:w-80 sm:shrink-0 sm:rounded-none sm:bg-sidebar sm:p-4 sm:pb-[calc(1rem+var(--keyboard))] sm:shadow-none sm:scroll-pb-0',
      ),
      h.Style({ '--keyboard': `${inputs.keyboardInset}px` }),
    ],
    [
      h.form(
        [
          h.AriaLabel(heading),
          h.Novalidate(true),
          h.Class('flex flex-col gap-4'),
          h.OnSubmit(Message.SubmittedEvent()),
          h.OnKeyDownPreventDefault(key =>
            key === 'Escape'
              ? Option.some(Message.PressedEscape())
              : Option.none(),
          ),
        ],
        [
          weatherView(inputs.maybeWeather, h),
          h.h2(
            [
              h.Id(headingId),
              h.Class('text-xs font-medium text-muted-foreground'),
            ],
            [heading],
          ),
          elsewhereView(open, h),
          input(
            {
              id: titleInputId,
              label: 'Title',
              labelClass: 'sr-only',
              placeholder: 'Title',
              className: 'h-9 text-base font-medium',
              value: fields.title,
              isInvalid: Option.isSome(maybeRefusal),
              onInput: value => Message.UpdatedTitle({ value }),
              attributes: [
                h.Autocomplete('off'),
                h.EnterKeyHint('done'),
                ...(Option.isSome(maybeRefusal)
                  ? [h.AriaDescribedBy(refusalId)]
                  : []),
              ],
            },
            h,
          ),
          typesView(fields, inputs.types, h),
          timingView(fields, open.timePicker, inputs.homeZone, h),
          repeatView(fields, open.preview, h),
          reminderView(fields.reminder, open.timePicker, maybeTypeDefault, h),
          completableView(open, h),
          locationView(open, h),
          descriptionView(open, h),
          Option.match(maybeRefusal, {
            onNone: () => h.empty,
            onSome: reason =>
              h.p(
                [
                  h.Id(refusalId),
                  h.Role('alert'),
                  h.Class('text-sm text-destructive'),
                ],
                [reason],
              ),
          }),
          // NOTE: in the bottom sheet the actions stay in view at its foot, above the keyboard, however
          // far the fields scroll; the sheet's own padding gives way to theirs. The sheet's scroll
          // padding keeps a focused field scrolled clear of them, "which occurrences?" in two rows
          // included, and they paint over the place suggestions too (`z-20`), which scroll under them
          // like the fields. They stick 2 px below the foot: at a fractional pixel ratio the WebView
          // paints them a pixel row short of it, and the fields scrolling under them show through.
          h.div(
            [
              h.Class(
                'max-sm:sticky max-sm:-bottom-0.5 max-sm:z-20 max-sm:-mx-4 max-sm:border-t max-sm:border-border max-sm:bg-card max-sm:px-4 max-sm:pt-3 max-sm:pb-[calc(0.75rem+max(0px,var(--safe-bottom)-var(--keyboard)))]',
              ),
            ],
            [
              Saving.guards.Choosing(open.saving)
                ? scopeChoiceView(
                    {
                      idPrefix: scopeChoiceId,
                      question:
                        open.saving.action === 'save'
                          ? 'This event repeats. Save the changes for:'
                          : 'This event repeats. Delete:',
                      scopes: open.saving.scopes,
                      onChoose: scope => Message.SelectedScope({ scope }),
                      onCancel: Message.ClickedCancelScope(),
                    },
                    h,
                  )
                : actionsView(open, h),
            ],
          ),
        ],
      ),
    ],
  )
}

/** Says, quietly, what another device did to the event while it was open here. */
const elsewhereView = (open: Open, h: HtmlBuilder<Message>): Html =>
  open.elsewhere === 'unchanged'
    ? h.empty
    : h.p(
        [h.Role('status'), h.Class('-mt-2 text-xs text-muted-foreground')],
        [
          open.elsewhere === 'changed'
            ? 'Changed on another device. Your edits here stay.'
            : 'Deleted on another device. Saving keeps it deleted.',
        ],
      )

const linkRefusalId = 'event-link-refusal'

/** The description as plain text, and below it the web and email addresses in it, each opening in
 *  the browser or mail app. Nothing in it is read as markup. */
const descriptionView = (open: Open, h: HtmlBuilder<Message>): Html => {
  const maybeRefusal = Option.filter(
    open.maybeOpenRefusal,
    refusal => refusal.of === 'link',
  )
  return Textarea.view(
    {
      id: 'event-description',
      rows: 4,
      value: open.fields.description,
      onInput: value => Message.UpdatedDescription({ value }),
      toView: attributes =>
        h.div(
          [h.Class(inputWrapperClass)],
          [
            h.label(
              [...attributes.label, h.Class(inputLabelClass)],
              ['Description'],
            ),
            h.textarea([
              ...attributes.textarea,
              h.Class(cn(inputClass, 'h-auto resize-y py-1.5')),
            ]),
            linksView(open.fields.description, h),
            refusalView(linkRefusalId, maybeRefusal, h),
          ],
        ),
    },
    h,
  )
}

/** The web and email addresses in the description, each a link-styled button. */
const linksView = (description: string, h: HtmlBuilder<Message>): Html =>
  Array.match(linksIn(description), {
    onEmpty: () => h.empty,
    onNonEmpty: links =>
      h.ul(
        [h.AriaLabel('Links'), h.Class('flex flex-col items-start')],
        Array.map(links, link =>
          h.keyed('li')(
            link.url,
            [h.Class('max-w-full')],
            [
              button(
                {
                  onClick: Message.ClickedLink({ url: link.url }),
                  variant: 'link',
                  size: 'xs',
                  className: 'h-auto max-w-full px-0 pt-0.5 pb-0 font-normal',
                },
                // Room below the text: `truncate` clips, and the underline sits under the baseline.
                h.span([h.Class('truncate pb-1')], [link.text]),
                h,
              ),
            ],
          ),
        ),
      ),
  })

/** Save and Cancel (Discard for a draft), and Delete for a saved event. */
const actionsView = (open: Open, h: HtmlBuilder<Message>): Html => {
  const isNew = Target.guards.New(open.target)
  const isSaving = Saving.guards.Saving(open.saving)
  return h.div(
    [h.Class('flex gap-2')],
    [
      button(
        {
          type: 'submit',
          isDisabled: isSaving,
          attributes: [h.Id(saveButtonId)],
        },
        'Save',
        h,
      ),
      button(
        { onClick: Message.ClickedDiscard(), variant: 'ghost' },
        isNew ? 'Discard' : 'Cancel',
        h,
      ),
      isNew
        ? h.empty
        : button(
            {
              onClick: Message.ClickedDelete(),
              isDisabled: isSaving,
              variant: 'destructive',
              className: 'ml-auto',
              attributes: [h.Id(deleteButtonId)],
            },
            'Delete',
            h,
          ),
    ],
  )
}

/** The "Can be checked off" toggle. A series repeating after each check-off is always checked off,
 *  so with that repeat chosen it shows checked and cannot be changed. */
// NOTE: a native checkbox rather than @foldkit/ui's Checkbox: it draws itself
// in the theme's accent (no foldcn item styles a `role="checkbox"` button yet), and fixed by the
// repeat it is disabled outright, out of the tab order, where Checkbox's `isDisabled` keeps it
// focusable.
const completableView = (open: Open, h: HtmlBuilder<Message>): Html => {
  const isAfterCompleted = open.fields.repeat.mode === 'afterCompleted'
  return h.div(
    [h.Class('flex flex-col gap-1')],
    [
      h.label(
        [
          h.For('event-completable'),
          pressOnDown(h),
          h.Class(
            cn(
              'flex w-fit items-center gap-2 text-sm pointer-coarse:h-12',
              isAfterCompleted && 'text-muted-foreground',
            ),
          ),
        ],
        [
          h.input([
            h.Id('event-completable'),
            h.Type('checkbox'),
            h.Checked(isAfterCompleted || open.fields.completable),
            h.Disabled(isAfterCompleted),
            h.Class('size-4 accent-primary disabled:opacity-60 phone:size-5'),
            ...(isAfterCompleted
              ? [h.AriaDescribedBy('event-completable-note')]
              : [h.OnClick(Message.ToggledCompletable())]),
          ]),
          'Can be checked off',
        ],
      ),
      isAfterCompleted
        ? h.p(
            [
              h.Id('event-completable-note'),
              h.Class('text-xs text-muted-foreground'),
            ],
            ['It repeats after each check-off.'],
          )
        : h.empty,
    ],
  )
}

/** The event's type, one of the user's types.
 *  NOTE: native radios rather than Foldkit's RadioGroup, for `segmentedView`'s reason: the browser gives
 *  arrow keys between them and a tap picks one, and the choice lives in the panel's Model. */
const typesView = (
  fields: Fields,
  types: ReadonlyArray<Type>,
  h: HtmlBuilder<Message>,
): Html =>
  h.fieldset(
    [h.Class('flex flex-col gap-1.5')],
    [
      h.legend([h.Class(cn(inputLabelClass, 'mb-1.5'))], ['Calendar']),
      Array.match(types, {
        onEmpty: () =>
          h.p(
            [h.Class('text-sm text-muted-foreground')],
            ['No calendars yet: add one in the sidebar.'],
          ),
        onNonEmpty: nonEmpty =>
          h.div(
            [h.Class('flex flex-wrap gap-1')],
            Array.map(nonEmpty, type =>
              typeOptionView(
                type,
                Option.contains(fields.maybeTypeId, type.id),
                h,
              ),
            ),
          ),
      }),
    ],
  )

const typeOptionView = (
  type: Type,
  isChosen: boolean,
  h: HtmlBuilder<Message>,
): Html =>
  h.keyed('label')(
    type.id,
    [
      h.For(typeOptionId(type.id)),
      pressOnDown(h),
      h.Class(
        'flex h-7 cursor-pointer items-center gap-1.5 rounded-md px-2 text-sm text-muted-foreground hover:bg-muted has-checked:bg-muted has-checked:text-foreground has-focus-visible:ring-2 has-focus-visible:ring-ring pointer-coarse:h-12 phone:px-3',
      ),
    ],
    [
      h.input([
        h.Id(typeOptionId(type.id)),
        h.Type('radio'),
        h.Name('event-type'),
        h.Value(type.id),
        h.Checked(isChosen),
        h.Class('sr-only'),
        h.OnChange(typeId => Message.SelectedType({ typeId })),
      ]),
      h.span([
        h.AriaHidden(true),
        h.Class('size-2.5 rounded-full'),
        h.Style({ backgroundColor: `var(--type-${type.color}-strong)` }),
      ]),
      type.name,
    ],
  )

const typeOptionId = (typeId: string) => `event-type-${typeId}`

const timingView = (
  fields: Fields,
  timePicker: TimePicker.Model,
  homeZone: string,
  h: HtmlBuilder<Message>,
): Html => {
  const startPicker: TimePicker.FieldConfig<Message> = {
    fieldId: timeFieldId,
    dial: clockDial,
    text: fields.time,
    // NOTE: no numeric keypad: a phone's lacks the ':' a time needs.
    inputMode: 'text',
    toParentMessage: toPanelMessage,
  }
  const lengthPicker: TimePicker.FieldConfig<Message> = {
    fieldId: durationFieldId,
    dial: lengthDial,
    text: fields.duration,
    inputMode: 'numeric',
    toParentMessage: toPanelMessage,
  }
  return h.div(
    [h.Class('flex flex-col gap-3')],
    [
      h.label(
        [
          h.For('event-all-day'),
          pressOnDown(h),
          h.Class('flex w-fit items-center gap-2 text-sm pointer-coarse:h-12'),
        ],
        [
          // NOTE: a native checkbox, not @foldkit/ui's Checkbox: see `completableView`.
          h.input([
            h.Id('event-all-day'),
            h.Type('checkbox'),
            h.Checked(fields.kind === 'allDay'),
            h.Class('size-4 accent-primary phone:size-5'),
            h.OnClick(Message.ToggledAllDay()),
          ]),
          'All day',
        ],
      ),
      h.div(
        [h.Class('grid grid-cols-2 gap-2')],
        fields.kind === 'timed'
          ? [
              dateFieldView('Date', fields.date, h),
              input(
                {
                  id: timeFieldId,
                  label: 'Start',
                  placeholder: 'HH:MM',
                  value: fields.time,
                  onInput: value => Message.UpdatedTime({ value }),
                  attributes: [
                    h.Autocomplete('off'),
                    ...TimePicker.fieldAttributes(timePicker, startPicker, h),
                  ],
                  labelAttributes: TimePicker.labelAttributes(startPicker, h),
                },
                h,
              ),
              input(
                {
                  id: durationFieldId,
                  label: 'Minutes',
                  // NOTE: text, not a number field: Android brings its keyboard up for a number field
                  // whatever `inputmode` says, so the flick columns would sit under it.
                  value: fields.duration,
                  onInput: value => Message.UpdatedDuration({ value }),
                  attributes: TimePicker.fieldAttributes(
                    timePicker,
                    lengthPicker,
                    h,
                  ),
                  labelAttributes: TimePicker.labelAttributes(lengthPicker, h),
                },
                h,
              ),
            ]
          : [
              dateFieldView('First day', fields.date, h),
              input(
                {
                  id: 'event-days',
                  label: 'Days',
                  type: 'number',
                  value: fields.days,
                  onInput: value => Message.UpdatedDays({ value }),
                  attributes: [h.InputMode('numeric')],
                },
                h,
              ),
            ],
      ),
      ...(fields.kind === 'timed'
        ? [
            TimePicker.pickerView(
              timePicker,
              {
                fieldId: timeFieldId,
                label: 'Start',
                toParentMessage: toPanelMessage,
              },
              h,
            ),
            TimePicker.pickerView(
              timePicker,
              {
                fieldId: durationFieldId,
                label: 'Minutes',
                toParentMessage: toPanelMessage,
              },
              h,
            ),
          ]
        : []),
      fields.kind === 'timed' && fields.zone !== homeZone
        ? h.p(
            [h.Class('text-xs text-muted-foreground')],
            [`Times in ${fields.zone}`],
          )
        : h.empty,
    ],
  )
}

/** A date as text, `YYYY-MM-DD`: a date picker would show it in the device's own order. */
const dateFieldView = (
  label: string,
  date: string,
  h: HtmlBuilder<Message>,
): Html =>
  input(
    {
      id: 'event-date',
      label,
      placeholder: 'YYYY-MM-DD',
      value: date,
      onInput: value => Message.UpdatedDate({ value }),
      attributes: [h.Autocomplete('off')],
    },
    h,
  )
