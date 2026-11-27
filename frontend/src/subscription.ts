import { Option } from 'effect'
import { Subscription } from 'foldkit'

import { Message } from './message'
import { type Model } from './model'
import { Calendar, Devices, Transfer } from './page'
import { AppRoute } from './route'

// SUBSCRIPTION

/** The calendar's keyboard shortcuts, while the calendar is the page shown; what another device
 *  changed, files dropped on the window and sync's status, on every page. */
export const subscriptions = Subscription.aggregate(
  Subscription.lift(Calendar.subscriptions)<Model, Message>({
    read: model =>
      AppRoute.guards.NotFound(model.route) ||
      AppRoute.guards.Settings(model.route) ||
      AppRoute.guards.Import(model.route) ||
      AppRoute.guards.Devices(model.route)
        ? Option.none()
        : Option.some(model.calendar),
    toParentMessage: message => Message.GotCalendarMessage({ message }),
  }),
  Subscription.lift(Calendar.documentSubscriptions)<Model, Message>({
    read: model => Option.some(model.calendar),
    toParentMessage: message => Message.GotCalendarMessage({ message }),
  }),
  Subscription.lift(Transfer.subscriptions)<Model, Message>({
    read: model => Option.some(model.transfer),
    toParentMessage: message => Message.GotTransferMessage({ message }),
  }),
  Subscription.lift(Devices.subscriptions)<Model, Message>({
    read: model => Option.some(model.devices),
    toParentMessage: message => Message.GotDevicesMessage({ message }),
  }),
)
