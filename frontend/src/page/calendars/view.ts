import { Array, Option } from 'effect'
import { AsyncData, Submodel } from 'foldkit'
import { Html, HtmlBuilder } from 'foldkit/html'

import { button } from '@/components/ui/button'
import { input } from '@/components/ui/input'

import { type Calendars } from '../../backend'
import { Message } from './message'
import { Adding, type Model } from './model'

// VIEW

export const view = Submodel.defineView<Model, Message>((model, h) =>
  h.main(
    [h.Class('mx-auto flex min-h-screen max-w-md flex-col gap-6 p-4')],
    [
      h.h1([h.Class('text-2xl font-semibold')], ['Calendars']),
      calendarsView(model, h),
      newCalendarFormView(model, h),
    ],
  ),
)

const calendarsView = (model: Model, h: HtmlBuilder<Message>): Html =>
  AsyncData.matchDataSplitEmpty(model.calendars, {
    onIdle: () => h.empty,
    onLoading: () => h.p([h.Class('text-muted-foreground')], ['Loading…']),
    onFailure: reason => failureView(reason, h),
    onData: calendars =>
      h.div(
        [h.Class('flex flex-col gap-2')],
        [
          Option.match(AsyncData.getError(model.calendars), {
            onNone: () => h.empty,
            onSome: reason => failureView(reason, h),
          }),
          calendarListView(calendars, h),
        ],
      ),
  })

const calendarListView = (
  calendars: typeof Calendars.Type,
  h: HtmlBuilder<Message>,
): Html =>
  Array.match(calendars, {
    onEmpty: () =>
      h.p([h.Class('text-muted-foreground')], ['No calendars yet.']),
    onNonEmpty: nonEmpty =>
      h.ul(
        [
          h.AriaLabel('Calendars'),
          h.Class('flex flex-col divide-y divide-border'),
        ],
        Array.map(nonEmpty, calendar =>
          h.keyed('li')(calendar.id, [h.Class('py-3')], [calendar.name]),
        ),
      ),
  })

const failureView = (reason: string, h: HtmlBuilder<Message>): Html =>
  h.div(
    [h.Role('alert'), h.Class('flex items-center justify-between gap-2')],
    [
      h.p([h.Class('text-destructive')], [reason]),
      button(
        {
          onClick: Message.ClickedRetryListCalendars(),
          variant: 'outline',
          size: 'sm',
        },
        'Try again',
        h,
      ),
    ],
  )

const newCalendarFormView = (model: Model, h: HtmlBuilder<Message>): Html => {
  const isSaving = Adding.guards.Saving(model.adding)
  return h.form(
    [
      h.AriaLabel('Add a calendar'),
      h.Class('flex flex-col gap-2'),
      h.OnSubmit(Message.SubmittedNewCalendar()),
    ],
    [
      h.div(
        [h.Class('flex gap-2')],
        [nameInputView(model, isSaving, h), submitButtonView(isSaving, h)],
      ),
      Adding.guards.Failed(model.adding)
        ? h.p(
            [h.Id(refusalId), h.Role('alert'), h.Class('text-destructive')],
            [model.adding.reason],
          )
        : h.empty,
    ],
  )
}

const refusalId = 'calendar-name-refusal'

const nameInputView = (
  model: Model,
  isSaving: boolean,
  h: HtmlBuilder<Message>,
): Html => {
  const isRefused = Adding.guards.Failed(model.adding)
  return input(
    {
      id: 'calendar-name',
      label: 'Calendar name',
      labelClass: 'sr-only',
      wrapperClass: 'min-w-0 flex-1',
      value: model.nameInput,
      placeholder: 'New calendar',
      isReadOnly: isSaving,
      isInvalid: isRefused,
      onInput: value => Message.UpdatedNameInput({ value }),
      attributes: [
        ...(isRefused ? [h.AriaDescribedBy(refusalId)] : []),
        h.Autocomplete('off'),
      ],
    },
    h,
  )
}

const submitButtonView = (isSaving: boolean, h: HtmlBuilder<Message>): Html =>
  button(
    { type: 'submit', isDisabled: isSaving },
    isSaving ? 'Adding…' : 'Add',
    h,
  )
