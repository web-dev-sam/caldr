import { Effect, Option, Schema } from 'effect'
import { Command, Update } from 'foldkit'
import { UrlRequest, load, pushUrl, replaceUrl } from 'foldkit/navigation'
import { modifyFields } from 'foldkit/struct'
import { toString as urlToString } from 'foldkit/url'

import { Message } from './message'
import { type Model } from './model'
import { Backups, Calendar, Devices, Settings, Transfer } from './page'
import {
  AppRoute,
  placeOf,
  placeRouter,
  transferRouter,
  urlToAppRoute,
} from './route'

// COMMAND

export const NavigateInternal = Command.define('NavigateInternal', {
  args: { url: Schema.String },
  messages: [Message.CompletedNavigateInternal],
  execute: ({ url }) =>
    pushUrl(url).pipe(Effect.as(Message.CompletedNavigateInternal())),
})

/** Replaces the address without a step in the history: `/` with the place the calendar chose, so Back
 *  does not land on `/` again, and a place within the days already shown. */
export const RedirectInternal = Command.define('RedirectInternal', {
  args: { url: Schema.String },
  messages: [Message.CompletedNavigateInternal],
  execute: ({ url }) =>
    replaceUrl(url).pipe(Effect.as(Message.CompletedNavigateInternal())),
})

const LoadExternal = Command.define('LoadExternal', {
  args: { href: Schema.String },
  messages: [Message.CompletedLoadExternal],
  execute: ({ href }) =>
    load(href).pipe(Effect.as(Message.CompletedLoadExternal())),
})

// UPDATE

type UpdateReturn = Update.Return<Model, Message>

const foldCalendarOutMessage = Calendar.OutMessage.match<
  Update.Step<Model, Message>
>({
  ChoseHome:
    ({ place }) =>
    model =>
      AppRoute.guards.Home(model.route)
        ? {
            model,
            commands: [RedirectInternal({ url: placeRouter(place) })],
          }
        : { model },
  RequestedPlace:
    ({ place }) =>
    model => ({
      model,
      commands: [NavigateInternal({ url: placeRouter(place) })],
    }),
  ReplacedPlace:
    ({ place }) =>
    model => ({
      model,
      commands: [RedirectInternal({ url: placeRouter(place) })],
    }),
})

/** Where the calendar lives in the root and how its Messages and OutMessages come up, shared by
 *  every calendar entry point. */
const calendarChild = {
  read: (model: Model) => Option.some(model.calendar),
  write: (model: Model, nextCalendar: Calendar.Model) =>
    modifyFields(model, { calendar: () => nextCalendar }),
  toParentMessage: (message: Calendar.Message) =>
    Message.GotCalendarMessage({ message }),
  foldOutMessage: foldCalendarOutMessage,
}

const foldCalendarEntry = <Input>(
  update: (calendar: Calendar.Model, input: Input) => Calendar.UpdateReturn,
) => Update.foldChild({ update, ...calendarChild })

const foldCalendar = foldCalendarEntry(Calendar.update)

const foldCalendarPlace = foldCalendarEntry(Calendar.changedPlace)

/** An import changed the document: the calendar asks for its types and days again, keeping an
 *  open draft and the Undo toast. */
const foldCalendarChanged = Update.foldChildStep({
  update: Calendar.changedDocument,
  ...calendarChild,
})

const foldSettings = Update.foldChild({
  update: Settings.update,
  read: (model: Model) => Option.some(model.settings),
  write: (model, nextSettings) =>
    modifyFields(model, { settings: () => nextSettings }),
  toParentMessage: message => Message.GotSettingsMessage({ message }),
})

/** The import page is shown again; its last report stays. */
const openTransfer = (model: Model): UpdateReturn =>
  Update.foldChildInit(Transfer.opened(model.transfer), {
    toParentModel: transfer =>
      modifyFields(model, { transfer: () => transfer }),
    toParentMessage: message => Message.GotTransferMessage({ message }),
  })

const foldTransfer = Update.foldChild({
  update: Transfer.update,
  read: (model: Model) => Option.some(model.transfer),
  write: (model, nextTransfer) =>
    modifyFields(model, { transfer: () => nextTransfer }),
  toParentMessage: message => Message.GotTransferMessage({ message }),
  foldOutMessage: Transfer.OutMessage.match<Update.Step<Model, Message>>({
    ReceivedDrop: () => model =>
      AppRoute.guards.Import(model.route)
        ? { model }
        : {
            model,
            commands: [NavigateInternal({ url: transferRouter() })],
          },
    Imported: () => foldCalendarChanged,
  }),
})

/** The settings page opens afresh, asking Rust again: a setting may have changed meanwhile. */
const openSettings = (model: Model): UpdateReturn =>
  Update.foldChildInit(Settings.init(), {
    toParentModel: settings =>
      modifyFields(model, { settings: () => settings }),
    toParentMessage: message => Message.GotSettingsMessage({ message }),
  })

/** The backups page opens afresh, asking Rust again; request numbers go on from the last visit. */
const openBackups = (model: Model): UpdateReturn =>
  Update.foldChildInit(Backups.opened(model.backups), {
    toParentModel: backups => modifyFields(model, { backups: () => backups }),
    toParentMessage: message => Message.GotBackupsMessage({ message }),
  })

const foldBackups = Update.foldChild({
  update: Backups.update,
  read: (model: Model) => Option.some(model.backups),
  write: (model, nextBackups) =>
    modifyFields(model, { backups: () => nextBackups }),
  toParentMessage: message => Message.GotBackupsMessage({ message }),
  foldOutMessage: Backups.OutMessage.match<Update.Step<Model, Message>>({
    Restored: () => foldCalendarChanged,
  }),
})

const foldBackupNotice = Update.foldChild({
  update: Backups.Notice.update,
  read: (model: Model) => Option.some(model.backupNotice),
  write: (model, nextNotice) =>
    modifyFields(model, { backupNotice: () => nextNotice }),
  toParentMessage: message => Message.GotBackupNoticeMessage({ message }),
})

/** The backups page left: what was done there (a key saved or made) may change the notice. */
const reloadBackupNotice = (model: Model): UpdateReturn =>
  Update.foldChildInit(Backups.Notice.reload(model.backupNotice), {
    toParentModel: backupNotice =>
      modifyFields(model, { backupNotice: () => backupNotice }),
    toParentMessage: message => Message.GotBackupNoticeMessage({ message }),
  })

const foldDevices = Update.foldChild({
  update: Devices.update,
  read: (model: Model) => Option.some(model.devices),
  write: (model, nextDevices) =>
    modifyFields(model, { devices: () => nextDevices }),
  toParentMessage: message => Message.GotDevicesMessage({ message }),
})

/** Leaving the devices page stops a code shown there and closes the camera. */
const leaveDevices = (model: Model): UpdateReturn =>
  Update.foldChildInit(Devices.left(model.devices), {
    toParentModel: devices => modifyFields(model, { devices: () => devices }),
    toParentMessage: message => Message.GotDevicesMessage({ message }),
  })

const isCalendarRoute = AppRoute.isAnyOf(['Home', 'Calendar', 'Month'])

export const update = (model: Model, message: Message) =>
  Message.match<UpdateReturn>(message, {
    ClickedLink: ({ request }) =>
      UrlRequest.match<UpdateReturn>(request, {
        Internal: ({ url }) => ({
          model,
          commands: [NavigateInternal({ url: urlToString(url) })],
        }),
        External: ({ href }) => ({
          model,
          commands: [LoadExternal({ href })],
        }),
      }),

    ChangedUrl: ({ url }) => {
      const nextRoute = urlToAppRoute(url)
      const isLeavingDevices =
        AppRoute.guards.Devices(model.route) &&
        !AppRoute.guards.Devices(nextRoute)
      const isLeavingCalendar =
        isCalendarRoute(model.route) && !isCalendarRoute(nextRoute)
      const isLeavingBackups =
        AppRoute.guards.Backups(model.route) &&
        !AppRoute.guards.Backups(nextRoute)
      return Update.combine(modifyFields(model, { route: () => nextRoute }), [
        routed => (isLeavingDevices ? leaveDevices(routed) : { model: routed }),
        routed => ({
          model: isLeavingCalendar
            ? modifyFields(routed, { calendar: Calendar.left })
            : routed,
        }),
        // NOTE: a new key's words and a typed key leave with the page.
        routed =>
          isLeavingBackups
            ? reloadBackupNotice(
                modifyFields(routed, { backups: Backups.left }),
              )
            : { model: routed },
        routed =>
          AppRoute.match<UpdateReturn>(nextRoute, {
            NotFound: () => ({ model: routed }),
            Settings: () => openSettings(routed),
            Backups: () => openBackups(routed),
            Import: () => openTransfer(routed),
            Devices: () => ({ model: routed }),
            Home: () => foldCalendarPlace(routed, placeOf(nextRoute)),
            Calendar: () => foldCalendarPlace(routed, placeOf(nextRoute)),
            Month: () => foldCalendarPlace(routed, placeOf(nextRoute)),
          }),
      ])
    },

    GotCalendarMessage: ({ message }) => foldCalendar(model, message),

    GotSettingsMessage: ({ message }) => foldSettings(model, message),

    GotBackupsMessage: ({ message }) => foldBackups(model, message),

    GotBackupNoticeMessage: ({ message }) => foldBackupNotice(model, message),

    GotTransferMessage: ({ message }) => foldTransfer(model, message),

    GotDevicesMessage: ({ message }) => foldDevices(model, message),

    CompletedNavigateInternal: () => ({ model }),
    CompletedLoadExternal: () => ({ model }),
  })
