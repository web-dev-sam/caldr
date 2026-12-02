import { Option } from 'effect'

type Elapsed = Readonly<{ amount: number; unit: 'minute' | 'hour' | 'day' }>

/** How long ago `at` (an instant) was, at `now` (milliseconds since 1970), in the largest whole unit;
 *  none under a minute, or when `at` is still to come (another device's clock ahead of this one). */
const elapsed = (at: string, now: number): Option.Option<Elapsed> => {
  const minutes = Math.floor((now - Date.parse(at)) / 60_000)
  if (minutes < 1) {
    return Option.none()
  }
  if (minutes < 60) {
    return Option.some({ amount: minutes, unit: 'minute' })
  }
  const hours = Math.floor(minutes / 60)
  if (hours < 24) {
    return Option.some({ amount: hours, unit: 'hour' })
  }
  return Option.some({ amount: Math.floor(hours / 24), unit: 'day' })
}

/** How long ago `at` (an instant) was, at `now` (milliseconds since 1970), in the largest whole unit:
 *  "just now", "5 min ago", "3 h ago", "2 days ago". */
export const ago = (at: string, now: number): string =>
  Option.match(elapsed(at, now), {
    onNone: () => 'just now',
    onSome: ({ amount, unit }) =>
      unit === 'minute'
        ? `${amount} min ago`
        : unit === 'hour'
          ? `${amount} h ago`
          : amount === 1
            ? '1 day ago'
            : `${amount} days ago`,
  })

/** `ago` for a glance, in as few letters: "just now", "13m ago", "13h ago", "500d ago". */
export const agoShort = (at: string, now: number): string =>
  Option.match(elapsed(at, now), {
    onNone: () => 'just now',
    onSome: ({ amount, unit }) => `${amount}${unit[0]} ago`,
  })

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
