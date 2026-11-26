import { Effect, Match, Option, Schema } from 'effect'

import { commands } from './generated/bindings'
import { AppErrorSchema, CalendarSchema } from './generated/schemas'

export const Calendar = CalendarSchema
export type Calendar = typeof Calendar.Type
export const Calendars = Schema.Array(Calendar)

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
          storage: ({ message }) => `Saving failed: ${message}`,
          workerStopped: () => 'caldr stopped working on that; try again.',
        }),
      ),
  })

const call = <A>(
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

export const listCalendars = call(Calendars, () => commands.listCalendars())

export const addCalendar = (name: string) =>
  call(Calendar, () => commands.addCalendar(name))
