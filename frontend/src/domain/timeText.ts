import { Option } from 'effect'

/** `H:MM` or `HH:MM` on the 24-hour clock as minutes since midnight; none for text that is no time
 *  (Rust says what is wrong with it on save). */
export const clockMinuteOf = (text: string): Option.Option<number> => {
  const match = /^(\d{1,2}):(\d{2})$/.exec(text.trim())
  const hour = Number(match?.[1])
  const minute = Number(match?.[2])
  return hour < 24 && minute < 60
    ? Option.some(hour * 60 + minute)
    : Option.none()
}

/** A whole number of minutes as typed; none for anything else. */
export const minuteCountOf = (text: string): Option.Option<number> =>
  Option.some(text.trim()).pipe(
    Option.filter(digits => /^\d+$/.test(digits)),
    Option.map(Number),
  )
