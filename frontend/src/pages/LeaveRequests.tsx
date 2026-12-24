import { useState } from 'react'
import { ApiError } from '../api/client'
import { days } from '../api/leave'
import { useApprovals, useChangeLeave, useHistory, type LeaveRequest } from '../api/leaveRequests'
import type { Span } from '../api/month'
import { named } from '../api/organisation'
import { fill, formatDate, useI18n } from '../i18n'
import { Alert, Badge, Button, Dialog, Empty, Field, Loaded, toast, useErrorText, useForm } from '../ui'

type Acting = { request: LeaveRequest; to: 'approve' | 'reject' | 'cancel' }

/** "3 Mar 2027 (from midday) - 5 Mar 2027". */
export function useWhen() {
  const { t, locale } = useI18n()
  return (leave: Span) => {
    const day = (date: string) => formatDate(date, locale, { day: 'numeric', month: 'short', year: 'numeric' })
    const from = leave.starts_midday ? ` (${t.fromMidday})` : ''
    const until = leave.ends_midday ? ` (${t.untilMidday})` : ''
    return leave.start_date === leave.end_date ? `${day(leave.start_date)}${from}${until}` : `${day(leave.start_date)}${from} - ${day(leave.end_date)}${until}`
  }
}

/** What the server left out, the viewer may not know: nothing is said in its place. */
function RequestList({ items, names, onAct }: { items: LeaveRequest[]; names?: boolean; onAct: (acting: Acting) => void }) {
  const { t, locale } = useI18n()
  const when = useWhen()
  return (
    <ul className="card divide-y divide-line">
      {items.map((request) => {
        const type = named(locale, request.leave_type, request.leave_type_ar)
        const about = `${names ? `${request.employee}, ` : ''}${when(request)}`
        const button = (to: Acting['to'], label: string, look: 'primary' | 'plain' = 'plain') => (
          <Button look={look} aria-label={`${label}: ${about}`} onClick={() => onAct({ request, to })}>{label}</Button>
        )
        return (
          <li key={request.id} className="space-y-2 p-4">
            <div className="flex flex-wrap items-start justify-between gap-2">
              <div className="min-w-0 break-words">
                {names && <p className="font-semibold"><bdi>{request.employee}</bdi></p>}
                <p className={names ? '' : 'font-semibold'}>{when(request)}</p>
                <p className="text-sm text-muted">
                  {type && <><bdi>{type}</bdi> · </>}{fill(t.lengthDays, { days: days(request.half_days) })}
                </p>
              </div>
              <Badge>{t.requestStatus[request.status] ?? request.status}</Badge>
            </div>
            {request.private_note && <p className="text-sm break-words">{t.privateNoteField}: <bdi>{request.private_note}</bdi></p>}
            {request.decision_note && <p className="text-sm break-words">{t.decisionNote}: <bdi>{request.decision_note}</bdi></p>}
            {(request.may_decide || request.may_cancel) && (
              <div className="flex flex-wrap justify-end gap-2">
                {request.may_cancel && button('cancel', t.cancelLeave)}
                {request.may_decide && <>{button('reject', t.reject)}{button('approve', t.approve, 'primary')}</>}
              </div>
            )}
          </li>
        )
      })}
    </ul>
  )
}

/** Lives beside the list, not in it, so that a refusal stays on screen when the list reloads without the request. */
function ActionDialog({ acting: { request, to }, onClose }: { acting: Acting; onClose: () => void }) {
  const { t } = useI18n()
  const when = useWhen()
  const change = useChangeLeave(request.id)
  const { fields, problem, submit } = useForm(change, (text) =>
    change.mutate({ to, note: text('note').trim() }, { onSuccess: () => { toast(t.saved); onClose() } }),
  )
  const stale = change.error instanceof ApiError && (change.error.status === 404 || change.error.code === 'already_decided')
  const [title, label] = { approve: [t.approveTitle, t.approve], reject: [t.rejectTitle, t.reject], cancel: [t.cancelLeave, t.cancelLeave] }[to]
  return (
    <Dialog title={title} onClose={onClose}>
      <form onSubmit={submit} noValidate className="space-y-4">
        <p><bdi className="font-semibold">{request.employee}</bdi><br />{when(request)}</p>
        <Alert>{problem}</Alert>
        {stale && <p className="text-sm text-muted">{t.listUpdated}</p>}
        {to !== 'cancel' && !stale && <Field name="note" dir="auto" maxLength={500} label={t.decisionNote} hint={t.decisionNoteHint} error={fields.note} />}
        <div className="flex justify-end gap-2">
          <Button onClick={onClose}>{t.close}</Button>
          {!stale && <Button type="submit" look="primary" disabled={change.isPending}>{label}</Button>}
        </div>
      </form>
    </Dialog>
  )
}

/** Shown only when something waits: most people never decide anything. */
export function Approvals() {
  const { t } = useI18n()
  const approvals = useApprovals()
  const [acting, setActing] = useState<Acting>()
  return (
    <>
      {(approvals.data?.items.length || (approvals.error && !approvals.data)) ? (
        <section className="space-y-3">
          <h2 className="font-semibold">{t.waitingForYou}</h2>
          <Loaded query={approvals}>{({ items }) => <RequestList items={items} names onAct={setActing} />}</Loaded>
        </section>
      ) : null}
      {acting && <ActionDialog acting={acting} onClose={() => setActing(undefined)} />}
    </>
  )
}

export function History({ employee, title }: { employee?: string; title: string }) {
  const { t } = useI18n()
  const history = useHistory(employee)
  const errorText = useErrorText()
  const [acting, setActing] = useState<Acting>()
  return (
    <section className="space-y-3">
      <h2 className="font-semibold">{title}</h2>
      <Loaded query={history}>
        {({ pages }) => {
          const items = pages.flatMap((page) => page.items)
          return items.length ? <RequestList items={items} onAct={setActing} /> : <Empty>{t.noRequests}</Empty>
        }}
      </Loaded>
      <Alert>{history.data && errorText(history.error)}</Alert>
      {history.hasNextPage && <Button disabled={history.isFetchingNextPage} onClick={() => void history.fetchNextPage()}>{t.more}</Button>}
      {acting && <ActionDialog acting={acting} onClose={() => setActing(undefined)} />}
    </section>
  )
}
