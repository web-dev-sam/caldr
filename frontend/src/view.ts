import { type Document, Html, HtmlBuilder } from 'foldkit/html'

import { Message } from './message'
import { type Model } from './model'
import { Calendar, Settings } from './page'
import { AppRoute, homeRouter, settingsRouter } from './route'

// VIEW

export const view = (model: Model, h: HtmlBuilder<Message>): Document => {
  const calendar = (): Document => ({
    title: 'caldr',
    body: h.submodel({
      slotId: 'calendar',
      model: model.calendar,
      view: Calendar.view,
      viewInputs: { settingsHref: settingsRouter() },
      toParentMessage: message => Message.GotCalendarMessage({ message }),
    }),
  })
  return AppRoute.match<Document>(model.route, {
    Home: calendar,
    Calendar: calendar,
    Month: calendar,
    Settings: () => ({
      title: 'Settings · caldr',
      body: h.submodel({
        slotId: 'settings',
        model: model.settings,
        view: Settings.view,
        viewInputs: { calendarHref: homeRouter() },
        toParentMessage: message => Message.GotSettingsMessage({ message }),
      }),
    }),
    NotFound: ({ path }) => ({
      title: 'Not found · caldr',
      body: notFoundView(path, h),
    }),
  })
}

const notFoundView = (path: string, h: HtmlBuilder<Message>): Html =>
  h.main(
    [h.Class('mx-auto flex min-h-screen max-w-md flex-col gap-4 p-4')],
    [
      h.h1([h.Class('text-2xl font-semibold')], ['Nothing here']),
      h.p(
        [h.Class('text-muted-foreground')],
        [`caldr has no page at ${path}.`],
      ),
      h.a(
        [h.Href(homeRouter()), h.Class('text-primary underline')],
        ['Back to the calendar'],
      ),
    ],
  )
