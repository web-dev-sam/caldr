import { Array, Option, Order } from 'effect'
import { AsyncData } from 'foldkit'

import { type DeviceStatus, type SyncStatus } from '../../backend'
import { ago, agoShort } from '../../domain/ago'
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

/** When any of `devices` last synced, at `now`: "just now" while one is connected and in sync. */
const newestSyncAgo = (
  devices: ReadonlyArray<DeviceStatus>,
  now: number,
): Option.Option<string> =>
  devices.some(device => device.connected && device.inSync)
    ? Option.some('just now')
    : Array.match(
        Array.getSomes(
          devices.map(device => Option.fromNullishOr(device.lastSyncedAt)),
        ),
        {
          onEmpty: () => Option.none(),
          onNonEmpty: ats =>
            Option.some(
              agoShort(
                Array.max(ats, Order.mapInput(Order.Number, Date.parse)),
                now,
              ),
            ),
        },
      )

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
          maybeAgo: Option.flatMap(model.maybeNow, now =>
            newestSyncAgo(devices, now),
          ),
        })
      },
    }),
  )
