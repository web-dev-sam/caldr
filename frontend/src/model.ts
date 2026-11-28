import { Schema } from 'effect'

import { Backups, Calendar, Devices, Settings, Transfer } from './page'
import { AppRoute } from './route'

// MODEL

export const Model = Schema.Struct({
  route: AppRoute,
  calendar: Calendar.Model,
  /** Opened afresh each time the address turns to `/settings`. */
  settings: Settings.Model,
  /** Opened afresh each time the address turns to `/backups`, so a new key's words are gone. */
  backups: Backups.Model,
  /** Kept between visits, so the last import's report stays; a file dropped on the window comes here
   *  from any page. */
  transfer: Transfer.Model,
  /** Kept for as long as the app runs: the top bar shows sync on every page. */
  devices: Devices.Model,
  /** Kept for as long as the app runs: a dismissed notice stays dismissed this session. */
  backupNotice: Backups.Notice.Model,
})
export type Model = typeof Model.Type
