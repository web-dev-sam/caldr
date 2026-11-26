import { Runtime, Update } from 'foldkit'
import { Url } from 'foldkit/url'

import { Message } from './message'
import { type Model } from './model'
import { Calendar } from './page'
import { placeOf, urlToAppRoute } from './route'

// INIT

export const init: Runtime.RoutingApplicationInit<Model, Message> = (
  url: Url,
) => {
  const route = urlToAppRoute(url)
  return Update.foldChildInit(Calendar.init(placeOf(route)), {
    toParentModel: calendar => ({ route, calendar }),
    toParentMessage: message => Message.GotCalendarMessage({ message }),
  })
}
