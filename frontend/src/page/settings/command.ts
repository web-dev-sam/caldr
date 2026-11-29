import { Effect, Schema } from 'effect'
import { Command } from 'foldkit'

import {
  MapsChoice,
  loadActiveHours,
  loadBackupStatus,
  loadSettings,
  setActiveHours,
  setCloseToTray,
  setMaps,
  setStartAtLogin,
} from '../../backend'
import { Message } from './message'
import { TypedHours } from './model'

// COMMAND

/** The active hours fields, which the mouse wheel and the flick columns set too. */
export const activeStartId = 'active-hours-start'
export const activeEndId = 'active-hours-end'

export const LoadSettings = Command.define('LoadSettings', {
  messages: [Message.SettledLoadSettings],
  execute: loadSettings.pipe(
    Effect.result,
    Effect.map(result => Message.SettledLoadSettings({ result })),
  ),
})

export const LoadBackupStatus = Command.define('LoadBackupStatus', {
  messages: [Message.SettledLoadBackupStatus],
  execute: loadBackupStatus.pipe(
    Effect.result,
    Effect.map(result => Message.SettledLoadBackupStatus({ result })),
  ),
})

export const LoadActiveHours = Command.define('LoadActiveHours', {
  messages: [Message.SettledLoadActiveHours],
  execute: loadActiveHours.pipe(
    Effect.result,
    Effect.map(result => Message.SettledLoadActiveHours({ result })),
  ),
})

export const SetActiveHours = Command.define('SetActiveHours', {
  args: { hours: TypedHours },
  messages: [Message.SucceededSetActiveHours, Message.FailedSetActiveHours],
  execute: ({ hours }) =>
    setActiveHours(hours.start, hours.end).pipe(
      Effect.map(kept => Message.SucceededSetActiveHours({ hours: kept })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSetActiveHours({ reason })),
      ),
    ),
})

export const SetCloseToTray = Command.define('SetCloseToTray', {
  args: { isOn: Schema.Boolean },
  messages: [Message.SucceededSetCloseToTray, Message.FailedSetCloseToTray],
  execute: ({ isOn }) =>
    setCloseToTray(isOn).pipe(
      Effect.map(settings => Message.SucceededSetCloseToTray({ settings })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSetCloseToTray({ reason })),
      ),
    ),
})

export const SetStartAtLogin = Command.define('SetStartAtLogin', {
  args: { isOn: Schema.Boolean },
  messages: [Message.SucceededSetStartAtLogin, Message.FailedSetStartAtLogin],
  execute: ({ isOn }) =>
    setStartAtLogin(isOn).pipe(
      Effect.map(settings => Message.SucceededSetStartAtLogin({ settings })),
      Effect.catch(reason =>
        Effect.succeed(Message.FailedSetStartAtLogin({ reason })),
      ),
    ),
})

export const SetMaps = Command.define('SetMaps', {
  args: { maps: MapsChoice },
  messages: [Message.SucceededSetMaps, Message.FailedSetMaps],
  execute: ({ maps }) =>
    setMaps(maps).pipe(
      Effect.map(settings => Message.SucceededSetMaps({ settings })),
      Effect.catch(reason => Effect.succeed(Message.FailedSetMaps({ reason }))),
    ),
})
