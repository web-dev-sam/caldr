import { defineMessageUnion } from 'foldkit/message'
import { UrlRequest } from 'foldkit/navigation'
import { Url } from 'foldkit/url'

import { Backups, Calendar, Devices, Settings, Transfer } from './page'

// MESSAGE

export const Message = defineMessageUnion({
  ClickedLink: { request: UrlRequest },
  ChangedUrl: { url: Url },
  CompletedNavigateInternal: {},
  CompletedLoadExternal: {},
  GotCalendarMessage: { message: Calendar.Message },
  GotSettingsMessage: { message: Settings.Message },
  GotBackupsMessage: { message: Backups.Message },
  GotBackupNoticeMessage: { message: Backups.Notice.Message },
  GotTransferMessage: { message: Transfer.Message },
  GotDevicesMessage: { message: Devices.Message },
})
export type Message = typeof Message.Type
