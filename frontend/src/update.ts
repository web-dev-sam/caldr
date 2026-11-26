import { Effect, Option, Schema } from 'effect'
import { Command, Update } from 'foldkit'
import { UrlRequest, load, pushUrl, replaceUrl } from 'foldkit/navigation'
import { modifyFields } from 'foldkit/struct'
import { toString as urlToString } from 'foldkit/url'

import { Message } from './message'
import { type Model } from './model'
import { Calendar } from './page'
import { AppRoute, placeOf, placeRouter, urlToAppRoute } from './route'

// COMMAND

export const NavigateInternal = Command.define('NavigateInternal', {
  args: { url: Schema.String },
  messages: [Message.CompletedNavigateInternal],
  execute: ({ url }) =>
    pushUrl(url).pipe(Effect.as(Message.CompletedNavigateInternal())),
})

/** Replaces the address without a step in the history: `/` with the place the calendar chose, so Back
 *  does not land on `/` again, and a place within the days already shown. */
export const RedirectInternal = Command.define('RedirectInternal', {
  args: { url: Schema.String },
  messages: [Message.CompletedNavigateInternal],
  execute: ({ url }) =>
    replaceUrl(url).pipe(Effect.as(Message.CompletedNavigateInternal())),
})

const LoadExternal = Command.define('LoadExternal', {
  args: { href: Schema.String },
  messages: [Message.CompletedLoadExternal],
  execute: ({ href }) =>
    load(href).pipe(Effect.as(Message.CompletedLoadExternal())),
})

// UPDATE

type UpdateReturn = Update.Return<Model, Message>

const foldCalendarOutMessage = Calendar.OutMessage.match<
  Update.Step<Model, Message>
>({
  ChoseHome:
    ({ place }) =>
    model =>
      AppRoute.guards.Home(model.route)
        ? {
            model,
            commands: [RedirectInternal({ url: placeRouter(place) })],
          }
        : { model },
  RequestedPlace:
    ({ place }) =>
    model => ({
      model,
      commands: [NavigateInternal({ url: placeRouter(place) })],
    }),
  ReplacedPlace:
    ({ place }) =>
    model => ({
      model,
      commands: [RedirectInternal({ url: placeRouter(place) })],
    }),
})

const foldCalendarEntry = <Input>(
  update: (calendar: Calendar.Model, input: Input) => Calendar.UpdateReturn,
) =>
  Update.foldChild({
    update,
    read: (model: Model) => Option.some(model.calendar),
    write: (model, nextCalendar) =>
      modifyFields(model, { calendar: () => nextCalendar }),
    toParentMessage: message => Message.GotCalendarMessage({ message }),
    foldOutMessage: foldCalendarOutMessage,
  })

const foldCalendar = foldCalendarEntry(Calendar.update)

const foldCalendarPlace = foldCalendarEntry(Calendar.changedPlace)

export const update = (model: Model, message: Message) =>
  Message.match<UpdateReturn>(message, {
    ClickedLink: ({ request }) =>
      UrlRequest.match<UpdateReturn>(request, {
        Internal: ({ url }) => ({
          model,
          commands: [NavigateInternal({ url: urlToString(url) })],
        }),
        External: ({ href }) => ({
          model,
          commands: [LoadExternal({ href })],
        }),
      }),

    ChangedUrl: ({ url }) => {
      const nextRoute = urlToAppRoute(url)
      const routed = modifyFields(model, { route: () => nextRoute })
      return AppRoute.guards.NotFound(nextRoute)
        ? { model: routed }
        : foldCalendarPlace(routed, placeOf(nextRoute))
    },

    GotCalendarMessage: ({ message }) => foldCalendar(model, message),

    CompletedNavigateInternal: () => ({ model }),
    CompletedLoadExternal: () => ({ model }),
  })
