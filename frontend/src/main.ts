import { Runtime, Update } from 'foldkit'
import { Url } from 'foldkit/url'

import { Message } from './message'
import { type Model } from './model'
import { Calendar } from './page'
import { urlToAppRoute } from './route'

// INIT

export const init: Runtime.RoutingApplicationInit<Model, Message> = (
  url: Url,
) =>
  Update.foldChildInit(Calendar.init(), {
    toParentModel: calendar => ({ route: urlToAppRoute(url), calendar }),
    toParentMessage: message => Message.GotCalendarMessage({ message }),
  })
