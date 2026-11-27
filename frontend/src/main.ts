import { Runtime, Update } from 'foldkit'
import { Url } from 'foldkit/url'

import { Message } from './message'
import { type Model } from './model'
import { Calendar, Settings } from './page'
import { AppRoute, placeOf, urlToAppRoute } from './route'

// INIT

/** The calendar always opens, so its keyboard and data are ready; the settings page only at its
 *  address. */
export const init: Runtime.RoutingApplicationInit<Model, Message> = (
  url: Url,
) => {
  const route = urlToAppRoute(url)
  const settingsInit = Settings.init()
  return Update.foldChildInits(
    {
      calendar: Calendar.init(placeOf(route)),
      settings: AppRoute.guards.Settings(route)
        ? settingsInit
        : { model: settingsInit.model },
    },
    {
      toParentModel: ({ calendar, settings }) => ({
        route,
        calendar,
        settings,
      }),
      folds: {
        calendar: {
          toParentMessage: message => Message.GotCalendarMessage({ message }),
        },
        settings: {
          toParentMessage: message => Message.GotSettingsMessage({ message }),
        },
      },
    },
  )
}
