import { Runtime, Update } from 'foldkit'
import { Url } from 'foldkit/url'

import { Message } from './message'
import { type Model } from './model'
import { Calendars } from './page'
import { urlToAppRoute } from './route'

// INIT

export const init: Runtime.RoutingApplicationInit<Model, Message> = (
  url: Url,
) =>
  Update.foldChildInit(Calendars.init(), {
    toParentModel: calendars => ({ route: urlToAppRoute(url), calendars }),
    toParentMessage: message => Message.GotCalendarsMessage({ message }),
  })
