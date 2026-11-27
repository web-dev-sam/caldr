import { Effect, Option, Queue, Stream } from 'effect'

import { onBackButtonPress } from '@tauri-apps/api/app'

/** Each press of Android's Back (the button or the gesture) while the stream runs; never on the
 *  desktop. Listening takes Back over: while nobody listens, the WebView goes back in its history,
 *  or caldr goes to the background with none left. So listen only while something is open to close. */
export const backPresses: Stream.Stream<void> = Stream.callback<void>(queue =>
  Effect.acquireRelease(
    Effect.option(
      Effect.tryPromise(() =>
        onBackButtonPress(() => {
          Queue.offerUnsafe(queue, undefined)
        }),
      ),
    ),
    maybeListener =>
      Option.match(maybeListener, {
        onNone: () => Effect.void,
        onSome: listener =>
          Effect.tryPromise(() => listener.unregister()).pipe(Effect.ignore),
      }),
  ).pipe(Effect.flatMap(() => Effect.never)),
)
