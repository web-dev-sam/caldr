import { type Document, Html, HtmlBuilder } from 'foldkit/html'

import { Message } from './message'
import { type Model } from './model'
import { Calendar } from './page'
import { AppRoute, calendarRouter } from './route'

// VIEW

export const view = (model: Model, h: HtmlBuilder<Message>): Document => ({
  title: AppRoute.match(model.route, {
    Calendar: () => 'caldr',
    NotFound: () => 'Not found · caldr',
  }),
  body: AppRoute.match(model.route, {
    Calendar: () =>
      h.submodel({
        slotId: 'calendar',
        model: model.calendar,
        view: Calendar.view,
        toParentMessage: message => Message.GotCalendarMessage({ message }),
      }),
    NotFound: ({ path }) => notFoundView(path, h),
  }),
})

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
        [h.Href(calendarRouter()), h.Class('text-primary underline')],
        ['Back to the calendar'],
      ),
    ],
  )
