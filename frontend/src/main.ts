import { Runtime, Update } from 'foldkit'
import { Url } from 'foldkit/url'

import { Message } from './message'
import { type Model } from './model'
import { Backups, Calendar, Devices, Settings, Transfer } from './page'
import { AppRoute, placeOf, urlToAppRoute } from './route'

// INIT

/** The calendar always opens, so its keyboard and data are ready, and sync's status is asked for, as
 *  the top bar shows it; the settings, backups and import pages ask Rust for anything only at their
 *  address. */
export const init: Runtime.RoutingApplicationInit<Model, Message> = (
  url: Url,
) => {
  const route = urlToAppRoute(url)
  const settingsInit = Settings.init()
  const backupsInit = Backups.init()
  const transferInit = Transfer.init()
  return Update.foldChildInits(
    {
      calendar: Calendar.init(placeOf(route)),
      settings: AppRoute.guards.Settings(route)
        ? settingsInit
        : { model: settingsInit.model },
      backups: AppRoute.guards.Backups(route)
        ? backupsInit
        : { model: backupsInit.model },
      transfer: AppRoute.guards.Import(route)
        ? transferInit
        : { model: transferInit.model },
      devices: Devices.init(),
      backupNotice: Backups.Notice.init(),
    },
    {
      toParentModel: ({
        calendar,
        settings,
        backups,
        transfer,
        devices,
        backupNotice,
      }) => ({
        route,
        calendar,
        settings,
        backups,
        transfer,
        devices,
        backupNotice,
      }),
      folds: {
        calendar: {
          toParentMessage: message => Message.GotCalendarMessage({ message }),
        },
        settings: {
          toParentMessage: message => Message.GotSettingsMessage({ message }),
        },
        backups: {
          toParentMessage: message => Message.GotBackupsMessage({ message }),
        },
        transfer: {
          toParentMessage: message => Message.GotTransferMessage({ message }),
        },
        devices: {
          toParentMessage: message => Message.GotDevicesMessage({ message }),
        },
        backupNotice: {
          toParentMessage: message =>
            Message.GotBackupNoticeMessage({ message }),
        },
      },
    },
  )
}
