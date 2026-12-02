/** The door to Rust: `call` runs a generated command and decodes its answer, reading a refusal as a
 *  sentence for the person; `heard` follows a Tauri event. */
import { Effect, Match, Option, Queue, Schema, Stream } from 'effect'

import { listen } from '@tauri-apps/api/event'

import {
  AppErrorSchema,
  BackupFailureSchema,
  ReminderErrorSchema,
  SyncFailureSchema,
} from '../generated/schemas'

const describeSyncFailure = (reason: typeof SyncFailureSchema.Type) =>
  Match.value(reason).pipe(
    Match.discriminatorsExhaustive('kind')({
      off: ({ message }) => `Sync is off: ${message}.`,
      notListening: () =>
        "Sync couldn't open its network port: restart caldr to try again.",
      badCode: () => 'A pairing code is eight digits.',
      badInvitation: () => "That QR code isn't a caldr pairing code.",
      notFound: () =>
        "Couldn't find a device showing that code: check both are on the same network.",
      severalShowing: () =>
        'More than one device on this network is showing a code like that: show a new code and try again.',
      unreachable: () =>
        "Couldn't reach the other device: check both are on the same network.",
      codeRefused: () =>
        'The other device refused the code: check it, or show a new one.',
      pairingClosed: () => 'The other device stopped pairing: show a new code.',
      wrongDevice: () =>
        "The device that answered isn't the one showing this QR code.",
      differentCalendar: () =>
        'The two devices hold different calendars: unpair one, then pair them again.',
      alreadyPaired: () =>
        'This device already syncs with other devices: unpair them first.',
      busy: () => 'The other device is busy: try again in a moment.',
      timedOut: () => 'The other device took too long to answer.',
      incompatible: () =>
        'The other device runs another version of caldr: update both.',
      notPaired: () =>
        "The other device doesn't know this one any more: pair them again.",
      noSuchDevice: () => 'That device is no longer paired.',
      nameEmpty: () => 'Give this device a name.',
      nameTooLong: ({ max }) => `A device name has at most ${max} characters.`,
      connectionFailed: () =>
        'The connection to the other device broke off: try again.',
      noLocalNetwork: () =>
        "caldr may not reach devices on this network: allow it in the phone's settings.",
    }),
  )

const describeBackupFailure = (reason: typeof BackupFailureSchema.Type) =>
  Match.value(reason).pipe(
    Match.discriminatorsExhaustive('kind')({
      wrongKey: () => "That's not the key for this backup.",
      notABackup: () => "That file isn't a caldr backup.",
      tooLarge: () => 'That file is larger than any caldr backup.',
      damaged: () => 'The backup file is damaged.',
      wordCount: ({ expected, found }) =>
        `The key is ${expected} words; that was ${found}.`,
      unknownWord: ({ position }) =>
        `Word ${position} isn't one of the key's words.`,
      wrongWords: () => 'One of the words is wrong or out of place.',
      damagedKey: () => 'The key in that file is damaged.',
      notAKeyFile: () => "That file isn't a backup key.",
      badPublicKey: () =>
        "The calendar's backup key is damaged: make a new one.",
      notEmpty: () => 'Only an empty calendar can start from a backup.',
      paired: () => 'Unpair this device before starting from a backup.',
      noSuchDevice: () => 'That device is no longer paired.',
      noDeviceKey: () =>
        "This device's state file can't be read, so it can't take part in backups.",
      failed: ({ message }) => `${message}.`,
    }),
  )

/** One sentence for a refused reminder, whether on a type or an event. */
const describeReminderError = (reason: typeof ReminderErrorSchema.Type) =>
  Match.value(reason).pipe(
    Match.discriminatorsExhaustive('kind')({
      tooEarly: ({ days }) =>
        `A reminder comes at most ${days} days before the event.`,
      notWhole: () =>
        'Type how long before the reminder comes as a whole number.',
    }),
  )

const describeFailure = (rejection: unknown): string =>
  Option.match(Schema.decodeUnknownOption(AppErrorSchema)(rejection), {
    onNone: () => `caldr could not be reached: ${String(rejection)}`,
    onSome: error =>
      Match.value(error).pipe(
        Match.discriminatorsExhaustive('kind')({
          invalidName: ({ reason }) =>
            Match.value(reason).pipe(
              Match.discriminatorsExhaustive('kind')({
                empty: () => 'Give the calendar a name.',
                tooLong: ({ max }) =>
                  `A calendar name has at most ${max} characters.`,
              }),
            ),
          invalidReminder: ({ reason }) => describeReminderError(reason),
          noSuchType: () => 'That calendar no longer exists.',
          lastType: () =>
            "The last calendar can't be deleted: every event needs one.",
          invalidEvent: ({ reason }) =>
            Match.value(reason).pipe(
              Match.discriminatorsExhaustive('kind')({
                emptyTitle: () => 'Give the event a title.',
                noType: () =>
                  'Add a calendar first: every event belongs to one.',
                titleTooLong: ({ max }) =>
                  `A title has at most ${max} characters.`,
                noDuration: () => 'An event lasts at least a minute.',
                noDays: () => 'An all-day event lasts at least one day.',
                tooLong: ({ days }) => `An event lasts at most ${days} days.`,
                unknownZone: ({ zone }) =>
                  `This device doesn't know the time zone ${zone}.`,
                outOfRange: () => "That date is outside caldr's calendar.",
                badDate: () => 'Write the date as YYYY-MM-DD.',
                badTime: () => 'Write the time as HH:MM, 00:00 to 23:59.',
                invalidRepeat: ({ reason }) =>
                  Match.value(reason).pipe(
                    Match.discriminatorsExhaustive('kind')({
                      noInterval: () =>
                        'Repeat every 1 or more days, weeks, months or years.',
                      noCount: () => 'End after at least 1 time.',
                      cycleLength: ({ min, max }) =>
                        `A pattern is ${min} to ${max} days long.`,
                      cycleAllOff: () => 'A pattern needs at least one day on.',
                      noDays: () =>
                        'Repeat at least 1 day after it was checked off.',
                      endAfterCompleted: () =>
                        "A repeat after checking off doesn't end.",
                      ordinalNotAllowed: () =>
                        'Only a monthly or yearly repeat can pick the first, second or last weekday.',
                      ordinalOutOfRange: ({ max }) =>
                        `A weekday counts from 1 to ${max}, or back from the end.`,
                      monthDayWithWeekly: () =>
                        "A weekly repeat can't pick days of the month.",
                      monthDayOutOfRange: () =>
                        'A day of the month is 1 to 31, or counts back from the end.',
                      monthOutOfRange: () => 'A month is 1 to 12.',
                      setPosOutOfRange: () =>
                        'A position is 1 to 366, or counts back from the end.',
                    }),
                  ),
                invalidReminder: ({ reason }) => describeReminderError(reason),
                noSuchOccurrence: () =>
                  'That occurrence is no longer part of the series.',
                notCompletable: () =>
                  "This event can't be checked off: make it completable first.",
                repeatForOne: () =>
                  'A change to the repeat, its end or checking off applies to this and following, or to all.',
                moveNeedsNewDays: () =>
                  'Moving the whole series to another day needs new repeat days.',
              }),
            ),
          noSuchEvent: () => 'That event no longer exists.',
          invalidActiveHours: ({ reason }) =>
            Match.value(reason).pipe(
              Match.discriminatorsExhaustive('kind')({
                badTime: () => 'Write each time as HH:MM, 00:00 to 23:59.',
                offQuarter: () =>
                  'Active hours start and end on a quarter hour, like 07:45.',
                endNotAfterStart: () =>
                  'Active hours end after they start, on the same day.',
              }),
            ),
          storage: ({ message }) => `Saving failed: ${message}`,
          workerStopped: () => 'caldr stopped working on that; try again.',
          couldNotOpenMaps: () => "Couldn't open the map.",
          notALink: () => 'caldr opens only web and email links.',
          placeWithoutCoordinates: () =>
            'Pick the place from the suggestions: it needs a spot on the map.',
          couldNotOpenLink: () => "Couldn't open the link.",
          couldNotChangeStartAtLogin: () => "Couldn't change start at login.",
          couldNotSaveSetting: ({ message }) =>
            `Couldn't save the setting: ${message}`,
          couldNotReadFile: () => "Couldn't read that file.",
          notACalendarFile: () =>
            "Couldn't read that file: it is not a calendar file.",
          unreadableCalendarFile: ({ reason }) =>
            `Couldn't read that file: ${reason}.`,
          couldNotWriteFile: () => "Couldn't save the file.",
          sync: ({ reason }) => describeSyncFailure(reason),
          backup: ({ reason }) => describeBackupFailure(reason),
        }),
      ),
  })

/** Runs a command and decodes its answer with `schema`; a refusal, or an answer of another shape,
 *  fails as a sentence. */
export const call = <A>(
  schema: Schema.Codec<A, unknown>,
  run: () => Promise<unknown>,
): Effect.Effect<A, string> =>
  Effect.tryPromise({ try: run, catch: describeFailure }).pipe(
    Effect.flatMap(answer =>
      Schema.decodeUnknownEffect(schema)(answer).pipe(
        Effect.mapError(
          issue => `caldr answered in an unexpected shape: ${issue.message}`,
        ),
      ),
    ),
  )

/** Each payload of the Tauri event `name` that `read` accepts, while the stream runs. */
export const heard = <A>(
  name: string,
  read: (payload: unknown) => Option.Option<A>,
): Stream.Stream<A> =>
  Stream.callback<A>(queue =>
    Effect.acquireRelease(
      Effect.tryPromise(() =>
        listen<unknown>(name, ({ payload }) => {
          const value = read(payload)
          if (Option.isSome(value)) {
            Queue.offerUnsafe(queue, value.value)
          }
        }),
      ).pipe(Effect.orElseSucceed(() => () => {})),
      unlisten => Effect.sync(unlisten),
    ).pipe(Effect.flatMap(() => Effect.never)),
  )
