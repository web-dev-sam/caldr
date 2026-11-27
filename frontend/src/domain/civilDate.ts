/** Whether `text` is a real civil date written `YYYY-MM-DD`: it reads back unchanged from the date it
 *  names, so `2026-02-30` (which would read back as 2 March) is not one. */
export const isCivilDate = (text: string): boolean => {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(text)) {
    return false
  }
  const noon = new Date(`${text}T12:00:00Z`)
  return (
    !Number.isNaN(noon.getTime()) && noon.toISOString().slice(0, 10) === text
  )
}
