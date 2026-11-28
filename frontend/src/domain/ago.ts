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
