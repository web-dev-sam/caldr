import { type Option } from 'effect'

/** What the top bar shows of sync, once a device is paired: the devices page works it out from sync's
 *  status, the calendar draws it. */
export type SyncIndicator = Readonly<{
  /** `syncing` while a device that just connected catches up; `synced` while one is connected;
   *  `notConnected` while none is. */
  state: 'synced' | 'syncing' | 'notConnected'
  /** The state in words: "Synced", "Syncing", "Not connected". */
  label: string
  /** One line per paired device: its name and whether it is connected, or when it last synced. */
  detail: string
  /** When any paired device last synced, for a glance: "just now" while one is connected and in
   *  sync, else "13m ago", "13h ago", "13d ago"; none before the first sync, or before the clock is
   *  read. */
  maybeAgo: Option.Option<string>
}>
