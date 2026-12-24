import { useState } from 'react'
import { Link } from 'react-router'
import { useSignedIn } from '../../api/auth'
import type { Schemas } from '../../api/client'
import { named, useAddJobChange, useChoices, useJobs } from '../../api/organisation'
import { fill, formatDate, useI18n } from '../../i18n'
import { Alert, Button, Dialog, Empty, Field, Icon, Loaded, Select, textLink, toast, useForm } from '../../ui'
import { Facts, Section } from '../EmployeePage'

type Employee = Schemas['Employee']

/** Where the person sits now; part of the directory, so everyone sees it. */
export function Place({ employee }: { employee: Employee }) {
  const { t, locale } = useI18n()
  return (
    <Section title={t.job}>
      <Facts
        rows={[
          [t.position, named(locale, employee.position, employee.position_ar)],
          [t.department, named(locale, employee.department, employee.department_ar)],
          [t.manager, employee.manager_id && <Link to={`/people/${employee.manager_id}`} className={textLink}>{employee.manager}</Link>],
        ]}
      />
    </Section>
  )
}

type Choices = NonNullable<ReturnType<typeof useChoices>['data']>
type Option = [id: string, label: string]

/**
 * Department, position and manager. What the record has now is always among the options, even a
 * manager who has left, so that saving never drops it unseen.
 */
export function JobChoices({ choices, employee, fields = {} }: { choices: Choices; employee?: Employee; fields?: Record<string, string> }) {
  const { t, locale } = useI18n()
  const units = (list: Choices['departments']) => list.map((unit): Option => [unit.id, named(locale, unit.name, unit.name_ar)])
  const selects = [
    ['department_id', t.department, units(choices.departments), employee?.department_id, named(locale, employee?.department, employee?.department_ar)],
    ['position_id', t.position, units(choices.positions), employee?.position_id, named(locale, employee?.position, employee?.position_ar)],
    ['manager_id', t.manager, choices.people.filter((p) => p.id !== employee?.id).map((p): Option => [p.id, p.full_name]), employee?.manager_id, employee?.manager ?? ''],
  ] as const
  return selects.map(([name, label, options, current, currentName]) => (
    <Select key={name} name={name} label={label} defaultValue={current ?? ''} error={fields[name]}>
      <option value="">{t.none}</option>
      {options.map(([id, text]) => <option key={id} value={id}>{text}</option>)}
      {current && !options.some(([id]) => id === current) && <option value={current}>{currentName}</option>}
    </Select>
  ))
}

export function JobHistory({ employee }: { employee: Employee }) {
  const { t, locale } = useI18n()
  const { company } = useSignedIn()
  const jobs = useJobs(employee.id)
  const [changing, setChanging] = useState(false)
  // Dates are YYYY-MM-DD, so they compare as text.
  const started = !employee.hire_date || employee.hire_date <= company.today
  return (
    <>
      {employee.can.edit_jobs && (started ? (
        <div className="flex justify-end">
          <Button look="primary" onClick={() => setChanging(true)}><Icon name="plus" />{t.changeJob}</Button>
        </div>
      ) : <p className="text-muted">{t.notStarted}</p>)}
      <Loaded query={jobs}>
        {(changes) =>
          changes.length === 0 ? (
            <Empty>{t.noJobs}</Empty>
          ) : (
            <ol className="card divide-y divide-line">
              {changes.map((change) => (
                <li key={change.id} className="space-y-1 p-4 break-words">
                  <p className="text-sm text-muted"><time dateTime={change.effective_on}>{formatDate(change.effective_on, locale, { dateStyle: 'medium' })}</time></p>
                  <p className="font-semibold">{named(locale, change.position, change.position_ar) || `${t.position}: ${t.none}`}</p>
                  <p>{named(locale, change.department, change.department_ar) || `${t.department}: ${t.none}`}</p>
                  <p className="text-sm">{t.manager}: {change.manager ?? t.none}</p>
                  {change.note && <p dir="auto" className="rounded-lg bg-soft px-3 py-2 text-sm">{change.note}</p>}
                  {change.recorded_by && <p className="text-sm text-muted">{fill(t.recordedBy, { email: `\u2066${change.recorded_by}\u2069` })}</p>}
                </li>
              ))}
            </ol>
          )
        }
      </Loaded>
      {changing && <ChangeDialog employee={employee} onClose={() => setChanging(false)} />}
    </>
  )
}

function ChangeDialog({ employee, onClose }: { employee: Employee; onClose: () => void }) {
  const { t } = useI18n()
  const { company } = useSignedIn()
  const choices = useChoices()
  const save = useAddJobChange(employee.id)
  const { fields, problem, submit } = useForm(save, (text) =>
    save.mutate(
      {
        effective_on: text('effective_on'),
        department_id: text('department_id') || null,
        position_id: text('position_id') || null,
        manager_id: text('manager_id') || null,
        note: text('note') || null,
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
    <Dialog title={t.changeJob} onClose={onClose}>
      <Loaded query={choices}>
        {(data) => (
          <form onSubmit={submit} noValidate className="space-y-4">
            <Alert>{problem}</Alert>
            <Field name="effective_on" type="date" label={t.effectiveOn} hint={t.effectiveHint} min={employee.hire_date ?? undefined} max={company.today} defaultValue={company.today} error={fields.effective_on} />
            <JobChoices choices={data} employee={employee} fields={fields} />
            <Field name="note" dir="auto" maxLength={500} label={t.note} hint={t.noteHint} error={fields.note} />
            <div className="flex justify-end gap-2">
              <Button onClick={onClose}>{t.cancel}</Button>
              <Button type="submit" look="primary" disabled={save.isPending}>{t.save}</Button>
            </div>
          </form>
        )}
      </Loaded>
    </Dialog>
  )
}
