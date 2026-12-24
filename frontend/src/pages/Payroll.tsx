import { useState } from 'react'
import { Link, useNavigate, useParams } from 'react-router'
import { useSignedIn } from '../api/auth'
import { ApiError, type Schemas } from '../api/client'
import { useDeleteRun, useFinalize, useRecalculate, useRun, useRuns, useStartRun } from '../api/payroll'
import { fill, useI18n } from '../i18n'
import { Alert, Badge, Button, Dialog, Empty, Field, Heading, Icon, Loaded, textLink, toast, useErrorText, useForm } from '../ui'
import { Money, monthName, PayslipRow } from './Payslips'

/** The server names the people; what to do about them is said here. */
function Refusal({ error }: { error: Error | null }) {
  const { t } = useI18n()
  const errorText = useErrorText()
  if (!error) return null
  const code = error instanceof ApiError ? error.code : ''
  const hints: Record<string, string> = { no_contract: t.noContractHint, negative_pay: t.negativePayHint }
  const hint = hints[code]
  return (
    <div className="space-y-1">
      <Alert>{errorText(error)}</Alert>
      {hint && <p className="text-sm text-muted">{hint} <Link to="/people" className={textLink}>{t.people}</Link></p>}
    </div>
  )
}

function Status({ status }: { status: string }) {
  const { t } = useI18n()
  return <Badge>{status === 'draft' ? t.draft : t.finalized}</Badge>
}

export function PayrollPage() {
  const { t, locale } = useI18n()
  const runs = useRuns()
  const [starting, setStarting] = useState(false)
  return (
    <>
      <Heading title={t.payroll} intro={t.payrollIntro}>
        <Button look="primary" onClick={() => setStarting(true)}><Icon name="plus" />{t.startRun}</Button>
      </Heading>
      <Loaded query={runs}>
        {(list) =>
          list.length === 0 ? (
            <Empty>{t.noRuns}</Empty>
          ) : (
            <ul className="card divide-y divide-line">
              {list.map((run) => (
                <li key={run.id}>
                  <Link to={`/payroll/${run.id}`} className="flex flex-wrap items-center justify-between gap-2 p-4 hover:bg-soft">
                    <span>
                      <span className="block font-semibold">{monthName(run.period, locale)}</span>
                      <span className="block text-sm text-muted">{fill(t.payslipCount, { count: String(run.payslips) })}</span>
                    </span>
                    <span className="ms-auto flex items-center gap-3">
                      <Status status={run.status} />
                      <span className="font-semibold"><Money minor={run.net_minor} /></span>
                    </span>
                  </Link>
                </li>
              ))}
            </ul>
          )
        }
      </Loaded>
      {starting && <StartDialog onClose={() => setStarting(false)} />}
    </>
  )
}

function StartDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n()
  const { company } = useSignedIn()
  const navigate = useNavigate()
  const start = useStartRun()
  const { fields, submit } = useForm(start, (text) =>
    start.mutate({ period: text('period') }, { onSuccess: (run) => void navigate(`/payroll/${run.id}`) }),
  )
  return (
    <Dialog title={t.startRun} onClose={onClose}>
      <form onSubmit={submit} noValidate className="space-y-4">
        <Refusal error={start.error} />
        {/* Some browsers show a plain text box for a month: the hint says how to type it. */}
        <Field name="period" type="month" dir="ltr" label={t.month} hint={t.monthHint} defaultValue={company.today.slice(0, 7)} error={fields.period} />
        <div className="flex justify-end gap-2">
          <Button onClick={onClose}>{t.cancel}</Button>
          <Button type="submit" look="primary" disabled={start.isPending}>{t.startRun}</Button>
        </div>
      </form>
    </Dialog>
  )
}

export function RunPage() {
  const { id = '' } = useParams()
  const run = useRun(id)
  return <Loaded query={run}>{(data) => <Run key={data.id} run={data} />}</Loaded>
}

function Run({ run }: { run: Schemas['PayrollRunDetail'] }) {
  const { t, locale } = useI18n()
  const navigate = useNavigate()
  const recalculate = useRecalculate(run.id)
  const finalize = useFinalize(run.id)
  const remove = useDeleteRun(run.id)
  const [asking, setAsking] = useState<'finalize' | 'delete'>()
  const month = monthName(run.period, locale)
  const draft = run.status === 'draft'
  const outdated = finalize.error instanceof ApiError && finalize.error.code === 'draft_outdated'
  const again = () => {
    finalize.reset()
    recalculate.mutate(undefined, { onSuccess: () => { toast(t.recalculated); setAsking(undefined) } })
  }
  const close = () => {
    setAsking(undefined)
    finalize.reset()
    remove.reset()
  }
  const totals = [
    [t.gross, run.gross_minor],
    [t.totalDeductions, run.gross_minor - run.net_minor],
    [t.net, run.net_minor],
  ] as const
  return (
    <>
      <Link to="/payroll" className={textLink}>{t.payroll}</Link>
      <Heading title={month} intro={fill(t.payslipCount, { count: String(run.payslips) })}>
        <Status status={run.status} />
      </Heading>
      <dl className="card grid gap-4 p-4 sm:grid-cols-3 sm:p-6">
        {totals.map(([label, minor]) => (
          <div key={label}>
            <dt className="text-sm text-muted">{label}</dt>
            <dd className="text-xl font-semibold break-words"><Money minor={minor} /></dd>
          </div>
        ))}
      </dl>
      {draft && <p className="text-sm text-muted">{t.draftHint}</p>}
      <Refusal error={recalculate.error} />
      <div className="flex flex-wrap gap-2">
        {draft && (
          <>
            <Button disabled={recalculate.isPending} onClick={again}>{t.recalculate}</Button>
            <Button look="primary" disabled={recalculate.isPending} onClick={() => setAsking('finalize')}>{t.finalize}</Button>
            <Button look="ghost" onClick={() => setAsking('delete')}>{t.deleteDraft}</Button>
          </>
        )}
        <a href={`/api/payroll-runs/${run.id}/export.csv`} download className={`${textLink} ms-auto inline-flex min-h-11 items-center px-2`}>{t.exportCsv}</a>
      </div>
      {run.items.length === 0 ? (
        <Empty>{t.noPayslips}</Empty>
      ) : (
        <ul className="card divide-y divide-line">
          {run.items.map((payslip) => <PayslipRow key={payslip.id} payslip={payslip} title={payslip.employee_name} />)}
        </ul>
      )}
      {asking === 'finalize' && (
        <Confirm
          title={`${t.finalize}: ${month}`}
          text={t.finalizeWarning}
          error={finalize.error ?? recalculate.error}
          busy={finalize.isPending || recalculate.isPending}
          // After a refusal as outdated, recalculating is what is left to do.
          label={outdated ? t.recalculate : t.finalize}
          onConfirm={outdated ? again : () => finalize.mutate(undefined, { onSuccess: () => { toast(t.saved); close() } })}
          onClose={close}
        />
      )}
      {asking === 'delete' && (
        <Confirm
          title={`${t.deleteDraft}: ${month}`}
          text={t.deleteDraftWarning}
          error={remove.error}
          busy={remove.isPending}
          label={t.delete}
          onConfirm={() => remove.mutate(undefined, { onSuccess: () => { toast(t.deleted); void navigate('/payroll', { replace: true }) } })}
          onClose={close}
        />
      )}
    </>
  )
}

function Confirm({ title, text, error, busy, label, onConfirm, onClose }: {
  title: string; text: string; error: Error | null; busy: boolean; label: string; onConfirm: () => void; onClose: () => void
}) {
  const { t } = useI18n()
  return (
    <Dialog title={title} onClose={onClose}>
      <div className="space-y-4">
        <Refusal error={error} />
        <p>{text}</p>
        <div className="flex justify-end gap-2">
          <Button onClick={onClose}>{t.cancel}</Button>
          <Button look="primary" disabled={busy} onClick={onConfirm}>{label}</Button>
        </div>
      </div>
    </Dialog>
  )
}
