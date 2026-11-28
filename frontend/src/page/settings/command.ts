import { Effect, Schema } from 'effect'
import { Command } from 'foldkit'

import {
  MapsChoice,
  loadBackupStatus,
  loadSettings,
  setCloseToTray,
  setMaps,
  setStartAtLogin,
} from '../../backend'
import { Message } from './message'

// COMMAND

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
