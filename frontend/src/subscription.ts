import { Option } from 'effect'
import { Subscription } from 'foldkit'

import { Message } from './message'
import { type Model } from './model'
import { Calendar } from './page'
import { AppRoute } from './route'

// SUBSCRIPTION

/** The calendar's keyboard shortcuts, while the calendar is the page shown. */
export const subscriptions = Subscription.lift(Calendar.subscriptions)<
  Model,
  Message
>({
  read: model =>
    AppRoute.guards.NotFound(model.route) ||
    AppRoute.guards.Settings(model.route)
      ? Option.none()
      : Option.some(model.calendar),
  toParentMessage: message => Message.GotCalendarMessage({ message }),
})
