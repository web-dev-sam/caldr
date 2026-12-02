import { Option } from 'effect'
import { Subscription } from 'foldkit'

import { Message } from './message'
import { type Model } from './model'
import { Backups, Calendar, Devices, Settings, Transfer } from './page'
import { AppRoute } from './route'

// SUBSCRIPTION

const isCalendarShown = ({ route }: Model): boolean =>
  AppRoute.guards.Home(route) ||
  AppRoute.guards.Calendar(route) ||
  AppRoute.guards.Month(route)

/** The calendar's keyboard shortcuts, the editor panel's wheel and the weather of the grid on screen,
 *  while the calendar is the page shown; the active hours' wheel, while settings are; copies of
 *  backups kept here, while the backups page is; what another device changed, files dropped on the
 *  window and sync's status, on every page. */
export const subscriptions = Subscription.aggregate(
  Subscription.lift(Backups.Notice.subscriptions)<Model, Message>({
    read: model => Option.some(model.backupNotice),
    toParentMessage: message => Message.GotBackupNoticeMessage({ message }),
  }),
  Subscription.lift(Calendar.subscriptions)<Model, Message>({
    read: model => Option.some(model.calendar),
    when: isCalendarShown,
    toParentMessage: message => Message.GotCalendarMessage({ message }),
  }),
  Subscription.lift(Calendar.editorSubscriptions)<Model, Message>({
    read: model => Option.some(model.calendar),
    when: isCalendarShown,
    toParentMessage: message => Message.GotCalendarMessage({ message }),
  }),
  Subscription.lift(Calendar.weatherSubscriptions)<Model, Message>({
    read: model => Option.some(model.calendar),
    when: isCalendarShown,
    toParentMessage: message => Message.GotCalendarMessage({ message }),
  }),
  Subscription.lift(Settings.subscriptions)<Model, Message>({
    read: model => Option.some(model.settings),
    when: ({ route }) => AppRoute.guards.Settings(route),
    toParentMessage: message => Message.GotSettingsMessage({ message }),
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
  Subscription.lift(Backups.subscriptions)<Model, Message>({
    read: model => Option.some(model.backups),
    when: ({ route }) => AppRoute.guards.Backups(route),
    toParentMessage: message => Message.GotBackupsMessage({ message }),
  }),
)
