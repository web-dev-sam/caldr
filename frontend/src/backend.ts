import { Effect, Match, Option, Schema } from 'effect'

import { commands } from './generated/bindings'
import { AppErrorSchema, ColorSchema, TypeSchema } from './generated/schemas'

export const Type = TypeSchema
export type Type = typeof Type.Type
export const Types = Schema.Array(Type)

export const Color = ColorSchema
export type Color = typeof Color.Type

/** The closed palette, in the order Rust declares it. */
export const palette: ReadonlyArray<Color> = ColorSchema.members.map(
  member => member.literal,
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
                empty: () => 'Give the type a name.',
                tooLong: ({ max }) =>
                  `A type name has at most ${max} characters.`,
              }),
            ),
          noSuchType: () => 'That type no longer exists.',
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

export const listTypes = call(Types, () => commands.listTypes())

export const addType = (name: string) =>
  call(Type, () => commands.addType(name))

export const renameType = (id: string, name: string) =>
  call(Type, () => commands.updateType(id, name, null))

export const recolorType = (id: string, color: Color) =>
  call(Type, () => commands.updateType(id, null, color))
