import { Option } from 'effect'
import { AsyncData, type Update } from 'foldkit'
import { modifyFields } from 'foldkit/struct'

import { AddCalendar, ListCalendars } from './command'
import { Message } from './message'
import { Adding, CalendarsData, type Model } from './model'

type UpdateReturn = Update.Return<Model, Message>

// INIT

export const init = (): UpdateReturn => ({
  model: {
    calendars: CalendarsData.Loading(),
    nameInput: '',
    adding: Adding.Idle(),
  },
  commands: [ListCalendars()],
})

// UPDATE

export const update = (model: Model, message: Message) =>
  Message.match<UpdateReturn>(message, {
    UpdatedNameInput: ({ value }) => ({
      model: modifyFields(model, {
        nameInput: () => value,
        adding: adding =>
          Adding.guards.Failed(adding) ? Adding.Idle() : adding,
      }),
    }),

    SubmittedNewCalendar: () =>
      Adding.guards.Saving(model.adding)
        ? { model }
        : {
            model: modifyFields(model, { adding: () => Adding.Saving() }),
            commands: [AddCalendar({ name: model.nameInput })],
          },

    // NOTE: list order is a Rust rule (`sort_for_display`), so the new calendar arrives in a fresh list.
    SucceededAddCalendar: () =>
      reloadCalendars(
        modifyFields(model, {
          nameInput: () => '',
          adding: () => Adding.Idle(),
        }),
      ),

    FailedAddCalendar: ({ reason }) => ({
      model: modifyFields(model, { adding: () => Adding.Failed({ reason }) }),
    }),

    ClickedRetryListCalendars: () => reloadCalendars(model),

    SettledListCalendars: ({ result }) => ({
      model: modifyFields(model, { calendars: AsyncData.settle(result) }),
    }),
  })

const reloadCalendars = (model: Model): UpdateReturn =>
  Option.match(AsyncData.revalidateOrLoad(model.calendars), {
    onNone: () => ({ model }),
    onSome: calendars => ({
      model: modifyFields(model, { calendars: () => calendars }),
      commands: [ListCalendars()],
    }),
  })
