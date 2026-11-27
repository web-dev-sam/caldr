import { Runtime, Update } from 'foldkit'
import { Url } from 'foldkit/url'

import { Message } from './message'
import { type Model } from './model'
import { Calendar, Settings, Transfer } from './page'
import { AppRoute, placeOf, urlToAppRoute } from './route'

// INIT

/** The calendar always opens, so its keyboard and data are ready; the settings and the import pages
 *  ask Rust for anything only at their address. */
export const init: Runtime.RoutingApplicationInit<Model, Message> = (
  url: Url,
) => {
  const route = urlToAppRoute(url)
  const settingsInit = Settings.init()
  const transferInit = Transfer.init()
  return Update.foldChildInits(
    {
      calendar: Calendar.init(placeOf(route)),
      settings: AppRoute.guards.Settings(route)
        ? settingsInit
        : { model: settingsInit.model },
      transfer: AppRoute.guards.Import(route)
        ? transferInit
        : { model: transferInit.model },
    },
    {
      toParentModel: ({ calendar, settings, transfer }) => ({
        route,
        calendar,
        settings,
        transfer,
      }),
      folds: {
        calendar: {
          toParentMessage: message => Message.GotCalendarMessage({ message }),
        },
        settings: {
          toParentMessage: message => Message.GotSettingsMessage({ message }),
        },
        transfer: {
          toParentMessage: message => Message.GotTransferMessage({ message }),
        },
      },
    },
  )
}
