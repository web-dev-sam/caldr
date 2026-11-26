import { type Document, Html, HtmlBuilder } from 'foldkit/html'

import { Message } from './message'
import { type Model } from './model'
import { Calendars } from './page'
import { AppRoute, calendarsRouter } from './route'

// VIEW

export const view = (model: Model, h: HtmlBuilder<Message>): Document => ({
  title: AppRoute.match(model.route, {
    Calendars: () => 'Calendars · caldr',
    NotFound: () => 'Not found · caldr',
  }),
  body: AppRoute.match(model.route, {
    Calendars: () =>
      h.submodel({
        slotId: 'calendars',
        model: model.calendars,
        view: Calendars.view,
        toParentMessage: message => Message.GotCalendarsMessage({ message }),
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
        [h.Href(calendarsRouter()), h.Class('text-primary underline')],
        ['Back to calendars'],
      ),
    ],
  )
