import { useId, useState } from 'react'
import { useSignedIn } from '../api/auth'
import type { Schemas } from '../api/client'
import { days, toHalfDays, useAddHoliday, useHolidays, useLeaveTypes, useSaveCompany, useSaveLeaveType } from '../api/leave'
import { named } from '../api/organisation'
import { formatDate, useI18n, weekdayName } from '../i18n'
import { Alert, Badge, Button, Check, Dialog, Empty, Field, Icon, Loaded, Select, toast, useForm } from '../ui'
import { Years } from './employee/LeaveTab'
import { Section } from './EmployeePage'
import { DeleteDialog } from './OrgUnits'

type LeaveType = Schemas['LeaveType']

export function WorkDays({ defaultValue, error }: { defaultValue: number[]; error?: string }) {
  const { t, locale } = useI18n()
  const id = useId()
  return (
    <div>
      <p id={id} className="text-sm font-semibold">{t.workDays}</p>
      <div role="group" aria-labelledby={id} className="mt-1 flex flex-wrap gap-2">
        {[1, 2, 3, 4, 5, 6, 7].map((day) => (
          <label key={day} className="relative">
            <input type="checkbox" name="work_days" value={day} defaultChecked={defaultValue.includes(day)} className="peer absolute inset-0 cursor-pointer opacity-0" />
            <span className="flex min-h-11 min-w-14 items-center justify-center rounded-lg border border-line px-3 text-sm font-semibold text-muted peer-checked:border-accent peer-checked:bg-accent/10 peer-checked:text-accent peer-focus-visible:outline-2 peer-focus-visible:outline-accent motion-safe:transition-colors">
              {weekdayName(day, locale)}
            </span>
          </label>
        ))}
      </div>
      {error && <p className="mt-1 text-sm text-alert">{error}</p>}
    </div>
  )
}

/** The name and time zone for an admin, the work week for HR; nothing for anyone else. */
export function CompanySettings() {
  const { t } = useI18n()
  const { company, is_admin, is_hr } = useSignedIn()
  const save = useSaveCompany()
  const { fields, problem, submit } = useForm(save, (text, data) =>
    save.mutate(
      {
        ...(is_admin && { name: text('name'), time_zone: text('time_zone') }),
        ...(is_hr && { work_days: data.getAll('work_days').map(Number) }),
      },
      { onSuccess: () => toast(t.saved) },
    ),
  )
  if (!is_admin && !is_hr) return null
  return (
    <Section title={t.company}>
      {/* Filled in again when the company changes, so an old value is never sent back. */}
      <form key={[company.name, company.time_zone, company.work_days].join()} onSubmit={submit} noValidate className="space-y-4">
        <Alert>{problem}</Alert>
        {is_admin && (
          <div className="grid items-start gap-4 sm:grid-cols-2">
            <Field name="name" dir="auto" label={t.companyName} defaultValue={company.name} error={fields.name} />
            <Select name="time_zone" label={t.timeZone} defaultValue={company.time_zone} error={fields.time_zone}>
              {[...new Set([company.time_zone, 'UTC', ...Intl.supportedValuesOf('timeZone')])].map((zone) => <option key={zone}>{zone}</option>)}
            </Select>
          </div>
        )}
        {is_hr && (
          <>
            <WorkDays defaultValue={company.work_days} error={fields.work_days} />
            <p className="text-sm text-muted">{t.workWeekHint}</p>
          </>
        )}
        <div className="flex justify-end">
          <Button type="submit" disabled={save.isPending}>{t.save}</Button>
        </div>
      </form>
    </Section>
  )
}

export function LeaveTypes() {
  const { t, locale } = useI18n()
  const types = useLeaveTypes()
  const [editing, setEditing] = useState<LeaveType | 'new'>()
  return (
    <section className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="font-semibold">{t.leaveTypes}</h2>
        <Button onClick={() => setEditing('new')}><Icon name="plus" />{t.addLeaveType}</Button>
      </div>
      <Loaded query={types}>
        {(list) =>
          list.length === 0 ? (
            <Empty>{t.noLeaveTypes}</Empty>
          ) : (
            <ul className="card divide-y divide-line">
              {list.map((type) => (
                <li key={type.id} className="flex items-center justify-between gap-2 p-4">
                  <div className="min-w-0 break-words">
                    <p className="font-semibold"><bdi>{named(locale, type.name, type.name_ar)}</bdi></p>
                    <p className="text-sm text-muted">
                      {[
                        type.paid ? t.paid : t.unpaid,
                        ...(type.tracks_balance
                          ? [`${t.daysAYear}: ${days(type.annual_half_days)}`, t.accruals[type.accrual], `${t.carryCap}: ${days(type.carry_cap_half_days)}`]
                          : [t.noBalance]),
                      ].join(' · ')}
                    </p>
                    {(type.confidential || type.archived) && (
                      <p className="mt-2 flex flex-wrap gap-2">
                        {type.confidential && <Badge>{t.confidential}</Badge>}
                        {type.archived && <Badge>{t.archived}</Badge>}
                      </p>
                    )}
                  </div>
                  <Button look="ghost" aria-label={`${t.edit}: ${named(locale, type.name, type.name_ar)}`} onClick={() => setEditing(type)}>{t.edit}</Button>
                </li>
              ))}
            </ul>
          )
        }
      </Loaded>
      {editing && <TypeDialog type={editing === 'new' ? undefined : editing} onClose={() => setEditing(undefined)} />}
    </section>
  )
}

function TypeDialog({ type, onClose }: { type?: LeaveType; onClose: () => void }) {
  const { t } = useI18n()
  const save = useSaveLeaveType(type?.id)
  const [tracks, setTracks] = useState(type?.tracks_balance ?? true)
  const { fields, problem, submit } = useForm(save, (text, data) =>
    save.mutate(
      {
        name: text('name'),
        name_ar: text('name_ar') || null,
        paid: type ? type.paid : data.has('paid'),
        tracks_balance: tracks,
        confidential: data.has('confidential'),
        // Without a balance these are not asked for; what is there stays. -1 is refused by the server.
        annual_half_days: tracks ? (toHalfDays(text('annual')) ?? -1) : (type?.annual_half_days ?? 0),
        accrual: tracks ? (text('accrual') as Schemas['Accrual']) : (type?.accrual ?? 'upfront'),
        carry_cap_half_days: tracks ? (toHalfDays(text('carry')) ?? -1) : (type?.carry_cap_half_days ?? 0),
        archived: data.has('archived'),
      },
      {
        onSuccess: () => {
          toast(t.saved)
          onClose()
        },
      },
    ),
  )
  const amount = { type: 'number', min: 0, step: 0.5, inputMode: 'decimal', dir: 'ltr', hint: t.halfSteps } as const
  return (
    <Dialog title={type ? t.editLeaveType : t.addLeaveType} onClose={onClose}>
      <form onSubmit={submit} noValidate className="space-y-4">
        <Alert>{problem}</Alert>
        <Field name="name" dir="auto" label={t.unitName} defaultValue={type?.name} error={fields.name} />
        <Field name="name_ar" lang="ar" dir="rtl" label={t.unitNameAr} hint={t.unitNameArHint} defaultValue={type?.name_ar ?? ''} error={fields.name_ar} />
        {type ? (
          <p className="text-sm text-muted">{type.paid ? t.paid : t.unpaid} · {type.tracks_balance ? t.tracksBalance : t.noBalance}. {t.fixedNow}</p>
        ) : (
          <fieldset>
            <Check name="paid" label={t.paid} defaultChecked />
            <Check label={t.tracksBalance} checked={tracks} onChange={(event) => setTracks(event.target.checked)} />
            <p className="text-sm text-alert">{t.fixedHint}</p>
          </fieldset>
        )}
        {(fields.paid || fields.tracks_balance) && <Alert>{fields.paid ?? fields.tracks_balance}</Alert>}
        {tracks && (
          <>
            <Field {...amount} name="annual" label={t.daysAYear} defaultValue={type && days(type.annual_half_days)} error={fields.annual_half_days} />
            <Select name="accrual" label={t.accrual} defaultValue={type?.accrual ?? 'monthly'} error={fields.accrual}>
              <option value="monthly">{t.accruals.monthly}</option>
              <option value="upfront">{t.accruals.upfront}</option>
            </Select>
            <Field {...amount} name="carry" label={t.carryCap} defaultValue={days(type?.carry_cap_half_days ?? 0)} error={fields.carry_cap_half_days} />
            {type && <p className="text-sm text-muted">{t.policyHint}</p>}
          </>
        )}
        <div>
          <Check name="confidential" label={t.confidential} defaultChecked={type?.confidential} />
          <p className="text-sm text-muted">{t.confidentialHint}</p>
        </div>
        {type && <Check name="archived" label={t.archivedHint} defaultChecked={type.archived} />}
        <div className="flex justify-end gap-2">
          <Button onClick={onClose}>{t.cancel}</Button>
          <Button type="submit" look="primary" disabled={save.isPending}>{t.save}</Button>
        </div>
      </form>
    </Dialog>
  )
}

/** Everyone reads the holidays; HR adds and removes them. */
export function Holidays() {
  const { t, locale } = useI18n()
  const { company, is_hr } = useSignedIn()
  const now = Number(company.today.slice(0, 4))
  const [year, setYear] = useState(now)
  const holidays = useHolidays(year)
  const [adding, setAdding] = useState(false)
  const [deleting, setDeleting] = useState<Schemas['Holiday']>()
  return (
    <section className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="font-semibold">{t.holidays}</h2>
        {is_hr && <Button onClick={() => setAdding(true)}><Icon name="plus" />{t.addHoliday}</Button>}
      </div>
      {/* A holiday added further off keeps its year on offer. */}
      <Years years={[...new Set([now - 1, now, now + 1, year])].sort()} year={year} onChange={setYear} />
      <Loaded query={holidays}>
        {(list) =>
          list.length === 0 ? (
            <Empty>{t.noHolidays}</Empty>
          ) : (
            <ul className="card divide-y divide-line">
              {list.map((holiday) => (
                <li key={holiday.day} className="flex flex-wrap items-center justify-between gap-2 p-4">
                  <div className="min-w-0 break-words">
                    <p className="font-semibold"><bdi>{named(locale, holiday.name, holiday.name_ar)}</bdi></p>
                    <p className="text-sm text-muted"><time dateTime={holiday.day}>{formatDate(holiday.day, locale, { weekday: 'long', day: 'numeric', month: 'long' })}</time></p>
                  </div>
                  {is_hr && <Button look="ghost" className="ms-auto" aria-label={`${t.delete}: ${named(locale, holiday.name, holiday.name_ar)}`} onClick={() => setDeleting(holiday)}>{t.delete}</Button>}
                </li>
              ))}
            </ul>
          )
        }
      </Loaded>
      {adding && <HolidayDialog onAdded={setYear} onClose={() => setAdding(false)} />}
      {deleting && <DeleteDialog path={`/holidays/${deleting.day}`} note={t.holidayDeleteHint} name={named(locale, deleting.name, deleting.name_ar)} onClose={() => setDeleting(undefined)} />}
    </section>
  )
}

function HolidayDialog({ onAdded, onClose }: { onAdded: (year: number) => void; onClose: () => void }) {
  const { t } = useI18n()
  const add = useAddHoliday()
  const { fields, problem, submit } = useForm(add, (text) =>
    add.mutate(
      { day: text('day'), name: text('name'), name_ar: text('name_ar') || null },
      {
        onSuccess: ({ day }) => {
          onAdded(Number(day.slice(0, 4)))
          toast(t.saved)
          onClose()
        },
      },
    ),
  )
  return (
    <Dialog title={t.addHoliday} onClose={onClose}>
      <form onSubmit={submit} noValidate className="space-y-4">
        {/* Also the refusal that names who would be overdrawn. */}
        <Alert>{problem}</Alert>
        <Field name="day" type="date" label={t.date} hint={t.holidayHint} error={fields.day} />
        <Field name="name" dir="auto" label={t.unitName} error={fields.name} />
        <Field name="name_ar" lang="ar" dir="rtl" label={t.unitNameAr} hint={t.unitNameArHint} error={fields.name_ar} />
        <div className="flex justify-end gap-2">
          <Button onClick={onClose}>{t.cancel}</Button>
          <Button type="submit" look="primary" disabled={add.isPending}>{t.save}</Button>
        </div>
      </form>
    </Dialog>
  )
}
