import { useState } from 'react'
import { useSignedIn } from '../../api/auth'
import type { Schemas } from '../../api/client'
import { days, toHalfDays, useAdjust, useBalances } from '../../api/leave'
import { named } from '../../api/organisation'
import { fill, formatTime, useI18n } from '../../i18n'
import { Alert, Button, Dialog, Empty, Field, Loaded, Select, toast, useForm } from '../../ui'

type Balance = Schemas['Balance']

export function Years({ years, year, onChange }: { years: number[]; year: number; onChange: (year: number) => void }) {
  const { t } = useI18n()
  return (
    <div role="group" aria-label={t.year} className="flex flex-wrap gap-2">
      {years.map((item) => (
        <Button key={item} look={item === year ? 'primary' : 'plain'} aria-pressed={item === year} onClick={() => onChange(item)}>{item}</Button>
      ))}
    </div>
  )
}

/** Signed amounts keep their sign in front, also in Arabic. */
const Amount = ({ value, sign }: { value: number; sign?: boolean }) => <bdi dir="ltr">{sign && value > 0 && '+'}{days(value)}</bdi>

export function Balances({ employee }: { employee: string }) {
  const { t } = useI18n()
  const { company, is_hr, employee_id } = useSignedIn()
  const now = Number(company.today.slice(0, 4))
  const [year, setYear] = useState(now)
  const balances = useBalances(employee, year)
  const [adjusting, setAdjusting] = useState(false)
  return (
    <>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <Years years={[now - 1, now, now + 1]} year={year} onChange={setYear} />
        {/* The server has the last word: HR changes their own only when nobody else is HR. */}
        {is_hr && !!balances.data?.length && <Button look="primary" onClick={() => setAdjusting(true)}>{t.adjustBalance}</Button>}
      </div>
      <Loaded query={balances}>
        {(list) =>
          list.length === 0 ? (
            <Empty>{fill(t.noBalances, { year: String(year) })}</Empty>
          ) : (
            <>
              <p className="text-sm text-muted">{t.allInDays}</p>
              <ul className="space-y-3">
                {list.map((balance) => <Row key={balance.leave_type_id} balance={balance} />)}
              </ul>
            </>
          )
        }
      </Loaded>
      {adjusting && balances.data && <AdjustDialog employee={employee} own={employee === employee_id} year={year} balances={balances.data} onClose={() => setAdjusting(false)} />}
    </>
  )
}

function Row({ balance }: { balance: Balance }) {
  const { t, locale } = useI18n()
  const { company } = useSignedIn()
  const parts = [
    [t.entitled, balance.entitled],
    ...(balance.accrued === balance.entitled ? [] : [[t.accrued, balance.accrued] as const]),
    [t.carried, balance.carried],
    [t.adjusted, balance.adjusted],
    [t.taken, balance.taken],
    [t.pending, balance.pending],
  ] as const
  return (
    <li className="card space-y-3 p-4 sm:p-6">
      <div className="flex flex-wrap items-end justify-between gap-2">
        <h2 className="min-w-0 font-semibold break-words"><bdi>{named(locale, balance.name, balance.name_ar)}</bdi></h2>
        <p className="ms-auto">
          <span className="text-sm text-muted">{t.available}</span> <span className="text-2xl font-semibold text-accent"><Amount value={balance.available} /></span>
        </p>
      </div>
      <dl className="grid grid-cols-2 gap-3 sm:grid-cols-3">
        {parts.map(([label, value]) => (
          <div key={label}>
            <dt className="text-sm text-muted">{label}</dt>
            <dd className="font-semibold"><Amount value={value} sign={label === t.adjusted} /></dd>
          </div>
        ))}
      </dl>
      {balance.lapses > 0 && (
        <p className="rounded-lg bg-soft px-3 py-2 text-sm">{fill(t.lapses, { year: String(balance.year), days: days(balance.lapses) })}</p>
      )}
      {balance.adjustments.length > 0 && (
        <div>
          <h3 className="text-sm font-semibold">{t.adjustments}</h3>
          <ul className="divide-y divide-line">
            {balance.adjustments.map((item, i) => (
              <li key={i} className="flex gap-3 py-2 text-sm">
                <span className="min-w-10 font-semibold"><Amount value={item.half_days} sign /></span>
                <div className="min-w-0 break-words">
                  <p dir="auto">{item.reason}</p>
                  <p className="text-muted">
                    <time dateTime={item.at}>{formatTime(item.at, locale, company.time_zone)}</time>
                    {item.recorded_by && <> · <bdi dir="ltr">{item.recorded_by}</bdi></>}
                  </p>
                </div>
              </li>
            ))}
          </ul>
        </div>
      )}
    </li>
  )
}

function AdjustDialog({ employee, own, year, balances, onClose }: { employee: string; own: boolean; year: number; balances: Balance[]; onClose: () => void }) {
  const { t, locale } = useI18n()
  const adjust = useAdjust(employee)
  const { fields, problem, submit } = useForm(adjust, (text) =>
    adjust.mutate(
      {
        leave_type_id: text('leave_type_id'),
        year,
        // Zero is what the server refuses, also for what is not a whole or half number.
        half_days: (toHalfDays(text('days')) ?? 0) * (text('direction') === 'remove' ? -1 : 1),
        reason: text('reason'),
      },
      {
        onSuccess: () => {
          toast(t.saved)
          onClose()
        },
      },
    ),
  )
  return (
    <Dialog title={`${t.adjustBalance} · ${year}`} onClose={onClose}>
      <form onSubmit={submit} noValidate className="space-y-4">
        <Alert>{fields.year ?? problem}</Alert>
        {own && <p className="text-sm text-muted">{t.ownAdjust}</p>}
        <Select name="leave_type_id" label={t.leaveType} error={fields.leave_type_id}>
          {balances.map((item) => <option key={item.leave_type_id} value={item.leave_type_id}>{named(locale, item.name, item.name_ar)}</option>)}
        </Select>
        {/* Two choices rather than a minus sign, which phone number pads lack. */}
        <Select name="direction" label={t.change}>
          <option value="add">{t.addDays}</option>
          <option value="remove">{t.removeDays}</option>
        </Select>
        <Field name="days" type="number" min={0} step={0.5} inputMode="decimal" dir="ltr" label={t.days} hint={t.halfSteps} error={fields.half_days} />
        <Field name="reason" dir="auto" maxLength={500} label={t.reason} hint={t.reasonHint} error={fields.reason} />
        <div className="flex justify-end gap-2">
          <Button onClick={onClose}>{t.cancel}</Button>
          <Button type="submit" look="primary" disabled={adjust.isPending}>{t.save}</Button>
        </div>
      </form>
    </Dialog>
  )
}
