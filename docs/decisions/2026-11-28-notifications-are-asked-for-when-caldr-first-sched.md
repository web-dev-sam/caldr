# Notifications are asked for when caldr first schedules a reminder

- Status: accepted
- Date: 2026-11-28
- Trace: omp session 01a21fc1-a9a6-7412-bf7f-1c50df69efe7

## Context

Android 13 and later show an app's notifications only after the person allows them, and an app
targeting 33+ must ask itself. caldr had a command for it (`ensure_notification_permission`) that no
page called, and every phone check granted the permission with `pm grant`, so a real fresh install
scheduled exact alarms whose notifications Android then dropped without a word. Reminders also reach
the phone without anyone setting one there: a type's default reminder, a calendar arriving by sync or
import.

## Options

- **At the first start**: the question comes before the person has seen the calendar, with no reason
  shown; Android's guidance is to ask in context.
- **In the panel, when "Before" is picked or a type gets a default reminder**: in context, but it
  misses every reminder that arrives by sync, import or a type default set on another device, which
  then never shows.
- **When caldr first schedules a reminder (Rust, after `batch`)**: one place that every path goes
  through, since an alarm is only ever set by a reschedule while caldr runs. It comes right after
  saving a reminder that falls in the next week, or at a start when the calendar already holds some.

## Decision

The reminders' reschedule asks when the permission was never asked (`PermissionState::Prompt`) and
something was scheduled, once the page has loaded; the question runs on a blocking task of its own, so
the reminders never wait for the person. Only a question never asked: after "Don't allow" (stored by
Tauri as prompt-with-rationale or denied) caldr does not ask again, and Android's settings decide.
Dismissing the question with Back counts as refused too (Tauri stores denied), so it never comes back.
A permission granted and later revoked in Android's settings leaves no stored answer, so caldr asks once
more at its next scheduling. The unused command and its frontend wrapper are gone, so there is one way
in.

## Consequences

The question can come at a start, over the page, when a calendar with reminders in the next week
arrives before the person has set one; the reason is the calendar itself. A reminder set further than
a week ahead is asked about at the first reschedule that reaches it, which is still before its alarm
exists. A person who refused once must turn notifications on in Android's settings; caldr shows no
hint, which is worth revisiting if a refusal turns out to be easy to make by mistake. The phone checks
skip `pm grant` with `# ask-notifications` to see the question.
