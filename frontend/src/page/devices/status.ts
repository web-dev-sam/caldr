import { Array, Option } from 'effect'
import { AsyncData } from 'foldkit'

import { type DeviceStatus, type SyncStatus } from '../../backend'
import { type SyncIndicator } from '../../domain/syncIndicator'
import { type Model } from './model'

/** The device in `status` that is not among the `known` ids: the one just paired. */
export const pairedSince = (
  known: ReadonlyArray<string>,
  status: SyncStatus,
): Option.Option<DeviceStatus> =>
  Array.findFirst(status.devices, device => !known.includes(device.id))

/** The ids of the devices `model`'s status lists. */
export const knownIds = (model: Model): ReadonlyArray<string> =>
  Option.match(AsyncData.getData(model.status), {
    onNone: () => [],
    onSome: status => Array.map(status.devices, device => device.id),
  })

/** How long ago `at` (an instant) was, at `now` (milliseconds since 1970), in the largest whole unit. */
const ago = (at: string, now: number): string => {
  const minutes = Math.floor((now - Date.parse(at)) / 60_000)
  if (minutes < 1) {
    return 'just now'
  }
  if (minutes < 60) {
    return `${minutes} min ago`
  }
  const hours = Math.floor(minutes / 60)
  if (hours < 24) {
    return `${hours} h ago`
  }
  const days = Math.floor(hours / 24)
  return days === 1 ? '1 day ago' : `${days} days ago`
}

/** A paired device's state in words: "Connected", "Syncing", "Last synced 5 min ago", "Never synced".
 *  A connected device syncs until Rust says it caught up. */
export const deviceStateText = (device: DeviceStatus, model: Model): string => {
  if (device.connected) {
    return device.inSync ? 'Connected' : 'Syncing'
  }
  return Option.match(Option.fromNullishOr(device.lastSyncedAt), {
    onNone: () => 'Never synced',
    onSome: at =>
      Option.match(model.maybeNow, {
        onNone: () => 'Not connected',
        onSome: now => `Last synced ${ago(at, now)}`,
      }),
  })
}

/** The time left before `closesAt` (an instant), at `now`, as `4:05`. */
export const countdownText = (closesAt: string, now: number): string => {
  const seconds = Math.max(0, Math.ceil((Date.parse(closesAt) - now) / 1000))
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`
}

/** The top bar's indicator, from sync's status: none until a device is paired. */
export const indicatorOf = (model: Model): Option.Option<SyncIndicator> =>
  Option.flatMap(AsyncData.getData(model.status), status =>
    Array.match(status.devices, {
      onEmpty: () => Option.none(),
      onNonEmpty: devices => {
        const state = devices.some(device => device.connected && !device.inSync)
          ? 'syncing'
          : devices.some(device => device.connected)
            ? 'synced'
            : 'notConnected'
        return Option.some({
          state,
          label:
            state === 'syncing'
              ? 'Syncing'
              : state === 'synced'
                ? 'Synced'
                : 'Not connected',
          detail: devices
            .map(device => `${device.name}: ${deviceStateText(device, model)}`)
            .join('\n'),
        })
      },
    }),
  )
