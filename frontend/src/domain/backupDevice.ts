import { type BackupDevice } from '../backend'

/** The backup device as the object of a sentence: its name, or "a device no longer paired" when
 *  the calendar names one this device is no longer paired with. */
export const deviceNoun = (device: BackupDevice): string =>
  device.name ?? 'a device no longer paired'
