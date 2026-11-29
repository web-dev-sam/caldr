import { Array, Equal, Option } from 'effect'
import { AsyncData, Submodel } from 'foldkit'
import { type Html, type HtmlBuilder } from 'foldkit/html'
import { ChevronLeft, Download, FileUp } from 'lucide'

import { pressOnDown } from '@/components/pressOnDown'
import { button } from '@/components/ui/button'
import { icon } from '@/lib/icons'

import {
  type CalendarReport,
  type ImportReport,
  type Type,
} from '../../backend'
import { Message } from './message'
import { Export, Import, type Model } from './model'

// VIEW

export type ViewInputs = Readonly<{
  /** The calendar's address, for the way back and "Show in calendar". */
  calendarHref: string
}>

export const view = Submodel.defineView<Model, Message, ViewInputs>(
  (model, { calendarHref }, h) =>
    h.main(
      [h.Class('mx-auto flex min-h-safe w-full max-w-xl flex-col gap-6 p-4')],
      [
        h.div(
          [h.Class('flex flex-col gap-3')],
          [
            h.a(
              [
                h.Href(calendarHref),
                pressOnDown(h),
                h.Class(
                  'flex items-center gap-1 self-start rounded-sm text-sm text-muted-foreground hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none pointer-coarse:h-12 phone:[&_svg]:size-6',
                ),
              ],
              [icon(h, ChevronLeft), 'Calendar'],
            ),
            h.h1([h.Class('text-xl font-semibold')], ['Import and export']),
          ],
        ),
        importView(model.import, calendarHref, h),
        exportView(model, h),
      ],
    ),
)

const sectionHeadingClass = 'text-sm font-medium'
const noteClass = 'text-sm text-muted-foreground'
const summaryClass =
  'cursor-pointer select-none rounded-sm focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none pointer-coarse:py-4'

const importView = (
  state: Import,
  calendarHref: string,
  h: HtmlBuilder<Message>,
): Html =>
  h.section(
    [h.AriaLabelledBy(importHeadingId), h.Class('flex flex-col gap-3')],
    [
      h.h2([h.Id(importHeadingId), h.Class(sectionHeadingClass)], ['Import']),
      h.p(
        [h.Class(noteClass)],
        [
          'A .ics file or Google Calendar’s export (.zip); nothing is added twice.',
        ],
      ),
      // NOTE: a native disclosure, as for the import's notes: needed once, then in the way.
      h.details(
        [h.Class('text-sm text-muted-foreground')],
        [
          h.summary(
            [h.Class(summaryClass), pressOnDown(h)],
            ['Where is Google’s export?'],
          ),
          h.p(
            [h.Class('mt-1')],
            [
              'On a computer, in Google Calendar: a calendar’s ⋮ → Settings and sharing → Calendar settings → Export calendar. All of them at once: Settings → Import & export → Export.',
            ],
          ),
        ],
      ),
      button(
        {
          onClick: Message.ClickedImportFile(),
          isDisabled:
            Import.guards.Choosing(state) || Import.guards.Importing(state),
          className: 'self-start',
        },
        [icon(h, FileUp), 'Import a file…'],
        h,
      ),
      Import.match(state, {
        Idle: () => h.empty,
        Choosing: () => h.empty,
        Importing: () =>
          h.p(
            [h.Role('status'), h.Class('text-sm text-muted-foreground')],
            ['Importing…'],
          ),
        Imported: ({ report }) => reportView(report, calendarHref, h),
        Failed: ({ reason }) =>
          h.p([h.Role('alert'), h.Class('text-sm text-destructive')], [reason]),
      }),
    ],
  )

const importHeadingId = 'import-heading'
const exportHeadingId = 'export-heading'

/** Per calendar: its type and what happened to its events; then, quietly, what was not kept as
 *  written. */
const reportView = (
  report: ImportReport,
  calendarHref: string,
  h: HtmlBuilder<Message>,
): Html => {
  const notes = report.calendars.flatMap(calendar =>
    calendar.notes.map(note => {
      const subject = note.event ?? calendar.kind.name
      const at = note.line === null ? '' : ` (line ${note.line})`
      return `${subject}: ${note.what}${at}, ${note.why}`
    }),
  )
  return h.div(
    [h.Class('flex flex-col gap-3')],
    [
      h.p(
        [h.Role('status'), h.Class('text-sm font-medium')],
        [
          Option.match(Option.fromNullishOr(report.fileName), {
            onNone: () => 'Imported.',
            onSome: name => `Imported ${name}.`,
          }) + skippedSentence(report.unreadable),
        ],
      ),
      h.ul(
        [h.Class('divide-y divide-border rounded-md border border-border')],
        [
          ...report.calendars.map(calendar => calendarView(calendar, h)),
          ...report.unreadable.map(({ name, reason }) =>
            h.li(
              [h.Class('flex flex-col gap-0.5 px-3 py-2 text-sm')],
              [
                h.span([h.Class('font-medium')], [name]),
                h.span(
                  [h.Class('text-destructive')],
                  [`Not imported: ${reason}`],
                ),
              ],
            ),
          ),
        ],
      ),
      Array.match(notes, {
        onEmpty: () => h.empty,
        onNonEmpty: lines =>
          // NOTE: a native disclosure: the notes are quiet reading, closed by default, and
          // `details` is keyboard- and screen-reader-ready with no state to keep in the Model.
          h.details(
            [h.Class('text-xs text-muted-foreground')],
            [
              h.summary(
                [h.Class(summaryClass), pressOnDown(h)],
                [
                  lines.length === 1
                    ? '1 thing was not kept as written'
                    : `${lines.length} things were not kept as written`,
                ],
              ),
              h.ul(
                [h.Class('mt-2 flex flex-col gap-1')],
                lines.map(line => h.li([], [line])),
              ),
            ],
          ),
      }),
      h.a(
        [
          h.Href(calendarHref),
          pressOnDown(h),
          h.Class(
            'self-start rounded-sm text-sm text-primary underline-offset-4 hover:underline focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none pointer-coarse:flex pointer-coarse:h-12 pointer-coarse:items-center',
          ),
        ],
        ['Show in calendar'],
      ),
    ],
  )
}

/** Part of the announced status line: a calendar that was not imported is shown below in red,
 *  which a screen reader would otherwise never hear about. */
const skippedSentence = (unreadable: ImportReport['unreadable']): string =>
  Array.match(unreadable, {
    onEmpty: () => '',
    onNonEmpty: skipped =>
      skipped.length === 1
        ? ' 1 calendar was not imported.'
        : ` ${skipped.length} calendars were not imported.`,
  })

const calendarView = (
  { kind, added, updated, unchanged }: CalendarReport,
  h: HtmlBuilder<Message>,
): Html =>
  h.li(
    [h.Class('flex items-center gap-2 px-3 py-2 text-sm')],
    [
      colorDot(kind, h),
      h.span([h.Class('min-w-0 flex-1 truncate font-medium')], [kind.name]),
      h.span(
        [h.Class('text-muted-foreground tabular-nums')],
        [`${added} added, ${updated} updated, ${unchanged} unchanged`],
      ),
    ],
  )

const colorDot = (kind: Type, h: HtmlBuilder<Message>): Html =>
  h.span([
    h.AriaHidden(true),
    h.Class('size-2.5 shrink-0 rounded-full'),
    h.Style({ backgroundColor: `var(--type-${kind.color}-strong)` }),
  ])

const exportView = (model: Model, h: HtmlBuilder<Message>): Html => {
  const isExporting = Export.guards.Exporting(model.export)
  return h.section(
    [h.AriaLabelledBy(exportHeadingId), h.Class('flex flex-col gap-3')],
    [
      h.h2([h.Id(exportHeadingId), h.Class(sectionHeadingClass)], ['Export']),
      h.p(
        [h.Class(noteClass)],
        ['A zip with one .ics file per calendar, for any calendar app.'],
      ),
      button(
        {
          onClick: Message.ClickedExport({ maybeTypeId: Option.none() }),
          isDisabled: isExporting,
          variant: 'outline',
          className: 'self-start',
        },
        [icon(h, Download), 'Export everything'],
        h,
      ),
      exportStatusView(model.export, Option.none(), h),
      AsyncData.matchData(model.types, {
        // NOTE: the list arrives in milliseconds; a loading line would only flicker.
        onEmpty: () => h.empty,
        onFailure: reason =>
          h.div(
            [h.Class('flex flex-col items-start gap-2')],
            [
              h.p(
                [h.Role('alert'), h.Class('text-sm text-destructive')],
                [reason],
              ),
              button(
                {
                  onClick: Message.ClickedRetryListExportTypes(),
                  variant: 'outline',
                  size: 'sm',
                },
                'Try again',
                h,
              ),
            ],
          ),
        onData: types =>
          Array.match(types, {
            onEmpty: () => h.empty,
            onNonEmpty: some =>
              // NOTE: one calendar alone (to share it, say) is the rarer need: closed by default.
              h.details(
                [h.Class('text-sm')],
                [
                  h.summary(
                    [
                      h.Class(`${summaryClass} text-muted-foreground`),
                      pressOnDown(h),
                    ],
                    ['Export one calendar'],
                  ),
                  h.ul(
                    [
                      h.Class(
                        'mt-2 divide-y divide-border rounded-md border border-border',
                      ),
                    ],
                    some.map(kind => typeRowView(kind, model.export, h)),
                  ),
                ],
              ),
          }),
      }),
    ],
  )
}

/** One type with its Export button, and what its export did under it. */
const typeRowView = (
  kind: Type,
  state: Export,
  h: HtmlBuilder<Message>,
): Html =>
  h.keyed('li')(
    kind.id,
    [h.Class('flex flex-col px-3 py-1.5 text-sm')],
    [
      h.div(
        [h.Class('flex items-center gap-2')],
        [
          colorDot(kind, h),
          h.span([h.Class('min-w-0 flex-1 truncate')], [kind.name]),
          button(
            {
              onClick: Message.ClickedExport({
                maybeTypeId: Option.some(kind.id),
              }),
              isDisabled: Export.guards.Exporting(state),
              variant: 'ghost',
              size: 'sm',
              attributes: [h.AriaLabel(`Export ${kind.name}`)],
            },
            'Export',
            h,
          ),
        ],
      ),
      exportStatusView(state, Option.some(kind.id), h),
    ],
  )

/** What the export asked for by the button of `maybeTypeId` (`None`: "Export everything") did, shown
 *  under that button; nothing under the others. */
const exportStatusView = (
  state: Export,
  maybeTypeId: Option.Option<string>,
  h: HtmlBuilder<Message>,
): Html =>
  Export.matchOrElse(
    state,
    {
      Exported: exported =>
        Equal.equals(exported.maybeTypeId, maybeTypeId)
          ? h.p(
              [h.Role('status'), h.Class('text-sm text-muted-foreground')],
              [`Saved ${exported.fileName}.`],
            )
          : h.empty,
      Failed: failed =>
        Equal.equals(failed.maybeTypeId, maybeTypeId)
          ? h.p(
              [h.Role('alert'), h.Class('text-sm text-destructive')],
              [failed.reason],
            )
          : h.empty,
    },
    () => h.empty,
  )
