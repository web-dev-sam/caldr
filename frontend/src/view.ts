import { type Document, Html, HtmlBuilder } from 'foldkit/html'

import { Message } from './message'
import { type Model } from './model'
import { Backups, Calendar, Devices, Settings, Transfer } from './page'
import {
  AppRoute,
  backupsRouter,
  devicesRouter,
  homeRouter,
  settingsRouter,
  transferRouter,
} from './route'

// VIEW

export const view = (model: Model, h: HtmlBuilder<Message>): Document => {
  const calendar = (): Document => ({
    title: 'caldr',
    body: h.submodel({
      slotId: 'calendar',
      model: model.calendar,
      view: Calendar.view,
      viewInputs: {
        settingsHref: settingsRouter(),
        transferHref: transferRouter(),
        devicesHref: devicesRouter(),
        maybeSync: Devices.indicatorOf(model.devices),
      },
      toParentMessage: message => Message.GotCalendarMessage({ message }),
    }),
  })
  return AppRoute.match<Document>(model.route, {
    Home: calendar,
    Calendar: calendar,
    Month: calendar,
    Settings: () => ({
      title: 'Settings · caldr',
      body: h.submodel({
        slotId: 'settings',
        model: model.settings,
        view: Settings.view,
        viewInputs: {
          calendarHref: homeRouter(),
          backupsHref: backupsRouter(),
        },
        toParentMessage: message => Message.GotSettingsMessage({ message }),
      }),
    }),
    Backups: () => ({
      title: 'Backups · caldr',
      body: h.submodel({
        slotId: 'backups',
        model: model.backups,
        view: Backups.view,
        viewInputs: { settingsHref: settingsRouter() },
        toParentMessage: message => Message.GotBackupsMessage({ message }),
      }),
    }),
    Import: () => ({
      title: 'Import and export · caldr',
      body: h.submodel({
        slotId: 'transfer',
        model: model.transfer,
        view: Transfer.view,
        viewInputs: { calendarHref: homeRouter() },
        toParentMessage: message => Message.GotTransferMessage({ message }),
      }),
    }),
    Devices: () => ({
      title: 'Devices · caldr',
      body: h.submodel({
        slotId: 'devices',
        model: model.devices,
        view: Devices.view,
        viewInputs: { calendarHref: homeRouter() },
        toParentMessage: message => Message.GotDevicesMessage({ message }),
      }),
    }),
    NotFound: ({ path }) => ({
      title: 'Not found · caldr',
      body: notFoundView(path, h),
    }),
  })
}

const notFoundView = (path: string, h: HtmlBuilder<Message>): Html =>
  h.main(
    [h.Class('mx-auto flex min-h-safe max-w-md flex-col gap-4 p-4')],
    [
      h.h1([h.Class('text-2xl font-semibold')], ['Nothing here']),
      h.p(
        [h.Class('text-muted-foreground')],
        [`caldr has no page at ${path}.`],
      ),
      h.a(
        [
          h.Href(homeRouter()),
          h.Class(
            'text-primary underline pointer-coarse:flex pointer-coarse:h-12 pointer-coarse:items-center',
          ),
        ],
        ['Back to the calendar'],
      ),
    ],
  )
