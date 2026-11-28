import { Option } from 'effect'

/** How long ago `at` (an instant) was, at `now` (milliseconds since 1970), in the largest whole unit:
 *  "just now", "5 min ago", "3 h ago", "2 days ago". */
export const ago = (at: string, now: number): string => {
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

/** When the newest `thing` was, as a sentence: "Last backup 3 h ago.", or "No copy yet." when
 *  there is none (`maybeAt` empty); nothing until the time of asking is known. */
export const newestLine = (
  thing: string,
  maybeAt: Option.Option<string>,
  maybeNow: Option.Option<number>,
): Option.Option<string> =>
  Option.match(maybeAt, {
    onNone: () => Option.some(`No ${thing} yet.`),
    onSome: at => Option.map(maybeNow, now => `Last ${thing} ${ago(at, now)}.`),
  })
