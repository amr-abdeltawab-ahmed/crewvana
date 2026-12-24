import { useState, type ReactNode } from 'react'
import { useParams, useSearchParams } from 'react-router'
import { useSignedIn } from '../api/auth'
import type { Schemas } from '../api/client'
import { useContracts, useEmployee, useInvite, usePrivate, useSaveContract, useSaveEmployee, useSavePrivate } from '../api/employees'
import { fill, formatDate, fromMinor, money, toMinor, useI18n } from '../i18n'
import { Alert, Badge, Button, Dialog, Empty, Field, Heading, Icon, Loaded, Select, toast, useErrorText, useForm } from '../ui'
import { kinds } from './PeoplePage'
import { Documents } from './employee/DocumentsTab'
import { JobHistory, Place } from './employee/JobTab'
import { Leaving } from './employee/Leaving'
import { Balances } from './employee/LeaveTab'
import { PersonPay } from './employee/PayTab'
import { History } from './LeaveRequests'

type Employee = Schemas['Employee']

export function EmployeePage() {
  const { id = '' } = useParams()
  const employee = useEmployee(id)
  return <Loaded query={employee}>{(data) => <Person key={data.id} employee={data} />}</Loaded>
}

function Person({ employee }: { employee: Employee }) {
  const { t } = useI18n()
  const me = useSignedIn()
  const [params, setParams] = useSearchParams()
  const { can, account } = employee
  const left = !!employee.last_day && employee.last_day < me.company.today
  // Documents are for HR and the person; the server says 404 to anyone else.
  const tabs = (['overview', 'job', 'pay', 'documents', 'leave'] as const).filter(
    // Balances are seen by the same people as the job history: HR, the person and the manager.
    (name) => ({ overview: true, job: can.view_jobs, pay: can.view_contracts, documents: me.is_hr || me.employee_id === employee.id, leave: can.view_jobs })[name],
  )
  const tab = tabs.find((name) => name === params.get('tab')) ?? 'overview'
  return (
    <>
      <Heading title={employee.full_name} intro={fill(t.number, { number: String(employee.number) })}>
        <div className="flex flex-wrap items-center gap-2">
          {account && !left && <Badge>{t.status[account]}</Badge>}
          {can.invite && !left && (account === 'none' || account === 'invited') && <Invite employee={employee} />}
          <Leaving employee={employee} />
        </div>
      </Heading>
      {tabs.length > 1 && (
        <div role="tablist" className="flex overflow-x-auto border-b border-line sm:gap-1">
          {tabs.map((name) => (
            <button key={name} type="button" role="tab" aria-selected={tab === name} onClick={() => setParams({ tab: name }, { replace: true })} className="-mb-px min-h-11 flex-1 cursor-pointer border-b-2 border-transparent px-1 text-sm font-semibold whitespace-nowrap text-muted hover:text-ink aria-selected:border-accent aria-selected:text-accent sm:flex-none sm:px-4 sm:text-base">
              {t[name]}
            </button>
          ))}
        </div>
      )}
      {tab === 'job' && <JobHistory employee={employee} />}
      {tab === 'pay' && (
        <>
          <Contracts employee={employee} />
          {me.is_hr && <PersonPay employee={employee} />}
        </>
      )}
      {tab === 'documents' && <Documents employee={employee} />}
      {tab === 'leave' && (
        <>
          <Balances employee={employee.id} />
          <History key={employee.id} employee={employee.id} title={t.requests} />
        </>
      )}
      {tab === 'overview' && (
        <>
          <Details employee={employee} />
          <Place employee={employee} />
          {can.view_private && <PrivateData employee={employee} />}
        </>
      )}
    </>
  )
}

function Invite({ employee }: { employee: Employee }) {
  const { t } = useI18n()
  const invite = useInvite(employee.id)
  const errorText = useErrorText()
  const link = invite.data?.link
  return (
    <>
      <Button
        look="primary"
        disabled={invite.isPending}
        onClick={() => invite.mutate(undefined, { onSuccess: ({ link, linked }) => link || toast(linked ? t.linked : t.invited) })}
      >
        {employee.account === 'invited' ? t.inviteAgain : t.invite}
      </Button>
      <Alert>{errorText(invite.error)}</Alert>
      {link && (
        <Dialog title={t.invite} onClose={() => invite.reset()}>
          <p className="text-muted">{t.inviteLink}</p>
          <p dir="ltr" className="my-3 rounded-lg bg-soft p-3 text-sm break-all select-all">{link}</p>
          <div className="flex justify-end gap-2">
            <Button onClick={() => invite.reset()}>{t.close}</Button>
            {/* The clipboard is offered only over https or on this computer. */}
            {navigator.clipboard && (
              <Button look="primary" onClick={() => void navigator.clipboard.writeText(link).then(() => toast(t.copied))}>{t.copy}</Button>
            )}
          </div>
        </Dialog>
      )}
    </>
  )
}

export function Section({ title, note, children }: { title: string; note?: string; children: ReactNode }) {
  return (
    <section className="card p-4 sm:p-6">
      <h2 className="font-semibold">{title}</h2>
      {note && <p className="text-sm text-muted">{note}</p>}
      <div className="mt-4">{children}</div>
    </section>
  )
}

/** Label and value pairs, for what the viewer may read but not change. */
export function Facts({ rows }: { rows: [string, ReactNode][] }) {
  return (
    <dl className="grid gap-4 sm:grid-cols-2">
      {rows.map(([label, value]) => (
        <div key={label} className="min-w-0">
          <dt className="text-sm text-muted">{label}</dt>
          <dd className="font-semibold break-words">{value || '-'}</dd>
        </div>
      ))}
    </dl>
  )
}

function Details({ employee }: { employee: Employee }) {
  const { t, locale } = useI18n()
  const save = useSaveEmployee(employee.id)
  const { fields, problem, submit } = useForm(save, (text) =>
    save.mutate(
      { full_name: text('full_name'), work_email: text('work_email'), hire_date: text('hire_date') },
      { onSuccess: () => toast(t.saved) },
    ),
  )
  const hired = employee.hire_date && formatDate(employee.hire_date, locale, { dateStyle: 'medium' })
  return (
    <Section title={t.details}>
      {employee.can.edit ? (
        <form onSubmit={submit} noValidate className="grid gap-4 sm:grid-cols-2">
          <div className="sm:col-span-2"><Alert>{problem}</Alert></div>
          <Field name="full_name" label={t.fullName} defaultValue={employee.full_name} error={fields.full_name} />
          <Field name="work_email" type="email" dir="ltr" label={t.workEmail} defaultValue={employee.work_email ?? ''} error={fields.work_email} />
          <Field name="hire_date" type="date" label={t.hireDate} defaultValue={employee.hire_date ?? ''} error={fields.hire_date} />
          <Button type="submit" className="justify-self-end sm:col-span-2" disabled={save.isPending}>{t.save}</Button>
        </form>
      ) : (
        <Facts rows={[[t.workEmail, <bdi dir="ltr">{employee.work_email}</bdi>], ...(hired ? [[t.hireDate, hired] as [string, ReactNode]] : [])]} />
      )}
    </Section>
  )
}

const privateFields = [
  ['birth_date', 'birthDate', 'date'],
  ['personal_email', 'personalEmail', 'email'],
  ['phone', 'phone', 'tel'],
  ['address', 'address', 'text'],
  ['emergency_contact', 'emergencyContact', 'text'],
  ['national_id', 'nationalId', 'text'],
  ['bank_account', 'bankAccount', 'text'],
] as const
const contact = ['phone', 'address', 'emergency_contact']

function PrivateData({ employee }: { employee: Employee }) {
  const { t } = useI18n()
  const query = usePrivate(employee.id)
  return (
    <Section title={t.privateData} note={t.privateNote}>
      <Loaded query={query}>{(data) => <PrivateForm employee={employee} data={data} />}</Loaded>
    </Section>
  )
}

function PrivateForm({ employee, data }: { employee: Employee; data: Schemas['Private'] }) {
  const { t, locale } = useI18n()
  const save = useSavePrivate(employee.id)
  const { can } = employee
  const editable = (name: string) => can.edit_private || (can.edit_contact && contact.includes(name))
  const { fields, problem, submit } = useForm(save, (text) => {
    // What may not be changed goes back as it came.
    const values = Object.fromEntries(privateFields.map(([name]) => [name, editable(name) ? text(name) : data[name]]))
    save.mutate({ ...values, version: data.version }, { onSuccess: () => toast(t.saved) })
  })
  const readOnly = privateFields.filter(([name]) => !editable(name))
  return (
    <div className="space-y-6">
      {readOnly.length > 0 && (
        <Facts
          rows={readOnly.map(([name, label]) => {
            const value = data[name]
            return [t[label], name === 'birth_date' && value ? formatDate(value, locale, { dateStyle: 'medium' }) : value && <bdi dir="ltr">{value}</bdi>]
          })}
        />
      )}
      {/* Filled in again when the record changes, so the inputs never lag behind the version. */}
      {(can.edit_private || can.edit_contact) && (
        <form key={data.version} onSubmit={submit} noValidate className="grid gap-4 sm:grid-cols-2">
          <div className="sm:col-span-2"><Alert>{problem}</Alert></div>
          {privateFields.filter(([name]) => editable(name)).map(([name, label, type]) => (
            <Field key={name} name={name} type={type} dir={name === 'address' || name === 'emergency_contact' ? 'auto' : 'ltr'} label={t[label]} defaultValue={data[name] ?? ''} error={fields[name]} />
          ))}
          <Button type="submit" className="justify-self-end sm:col-span-2" disabled={save.isPending}>{t.save}</Button>
        </form>
      )}
    </div>
  )
}

function Contracts({ employee }: { employee: Employee }) {
  const { t, locale } = useI18n()
  const { company } = useSignedIn()
  const query = useContracts(employee.id)
  const [editing, setEditing] = useState<Schemas['Contract'] | 'new'>()
  const day = (date: string) => formatDate(date, locale, { dateStyle: 'medium' })
  const add = employee.can.edit_contracts && (
    <Button look="primary" onClick={() => setEditing('new')}><Icon name="plus" />{t.addContract}</Button>
  )
  return (
    <>
      <Loaded query={query}>
        {(contracts) =>
          contracts.length === 0 ? (
            <Empty action={add}>{t.noContracts}</Empty>
          ) : (
            <>
              <div className="flex justify-end">{add}</div>
              <ul className="card divide-y divide-line">
                {contracts.map((contract) => (
                  <li key={contract.id} className="flex flex-wrap items-center justify-between gap-3 p-4">
                    <div>
                      <p className="font-semibold">{t.kinds[contract.kind]}</p>
                      <p className="text-sm text-muted">{day(contract.start)} - {contract.end ? day(contract.end) : t.openEnded}</p>
                    </div>
                    <div className="ms-auto flex items-center gap-3">
                      <p className="text-lg font-semibold">{money(contract.salary_minor, company.currency, company.currency_decimals, locale)}</p>
                      {employee.can.edit_contracts && <Button look="ghost" onClick={() => setEditing(contract)}>{t.edit}</Button>}
                    </div>
                  </li>
                ))}
              </ul>
            </>
          )
        }
      </Loaded>
      {editing && <ContractDialog employee={employee.id} contract={editing === 'new' ? undefined : editing} onClose={() => setEditing(undefined)} />}
    </>
  )
}

function ContractDialog({ employee, contract, onClose }: { employee: string; contract?: Schemas['Contract']; onClose: () => void }) {
  const { t } = useI18n()
  const { company } = useSignedIn()
  const save = useSaveContract(employee, contract?.id)
  const { fields, problem, submit } = useForm(save, (text) =>
    save.mutate(
      {
        kind: text('kind') as Schemas['ContractKind'],
        start: text('start'),
        end: text('end') || null,
        salary_minor: toMinor(text('salary'), company.currency_decimals),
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
    <Dialog title={contract ? t.editContract : t.addContract} onClose={onClose}>
      <form onSubmit={submit} noValidate className="space-y-4">
        <Alert>{problem}</Alert>
        <Select name="kind" label={t.kind} defaultValue={contract?.kind}>
          {kinds.map((kind) => <option key={kind} value={kind}>{t.kinds[kind]}</option>)}
        </Select>
        <Field name="start" type="date" label={t.start} defaultValue={contract?.start ?? company.today} error={fields.start} />
        <Field name="end" type="date" label={t.end} hint={t.endHint} defaultValue={contract?.end ?? ''} error={fields.end} />
        <Field name="salary" inputMode="decimal" dir="ltr" label={`${t.salary} (${company.currency})`} defaultValue={contract && fromMinor(contract.salary_minor, company.currency_decimals)} error={fields.salary_minor} />
        <div className="flex justify-end gap-2">
          <Button onClick={onClose}>{t.cancel}</Button>
          <Button type="submit" look="primary" disabled={save.isPending}>{t.save}</Button>
        </div>
      </form>
    </Dialog>
  )
}
