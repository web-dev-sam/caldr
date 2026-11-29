/** `HH:MM` on the 24-hour clock of `minute` minutes since midnight, whatever the locale. */
export const clockTime = (minute: number): string =>
  `${String(Math.floor(minute / 60)).padStart(2, '0')}:${String(minute % 60).padStart(2, '0')}`
