import { useDeferredValue, useState } from 'react'
import { Link, useNavigate } from 'react-router'
import { useSignedIn } from '../api/auth'
import type { Schemas } from '../api/client'
import { useAddEmployee, usePages } from '../api/employees'
import { useChoices } from '../api/organisation'
import { toMinor, useI18n } from '../i18n'
import { Alert, Button, ButtonLink, Empty, Field, Heading, Icon, Loaded, Select, toast, useForm } from '../ui'
import { JobChoices } from './employee/JobTab'

export function PeoplePage() {
  const { t } = useI18n()
  const me = useSignedIn()
  const [search, setSearch] = useState('')
  const people = usePages<Schemas['DirectoryEntry']>('/employees', useDeferredValue(search.trim()))
  const add = me.is_hr && (
    <ButtonLink to="/people/new" look="primary"><Icon name="plus" />{t.addEmployee}</ButtonLink>
  )
  return (
    <>
      <Heading title={t.people} intro={t.directory}>{add}</Heading>
      <input type="search" value={search} onChange={(event) => setSearch(event.target.value)} aria-label={t.search} placeholder={t.search} className="min-h-11 w-full rounded-lg border border-line bg-surface px-3" />
      <Loaded query={people}>
        {({ pages }) => {
          const items = pages.flatMap((page) => page.items)
          if (!items.length) return <Empty action={!search && add}>{search ? t.noMatch : t.noPeople}</Empty>
          return (
            <ul className="card divide-y divide-line overflow-hidden">
              {items.map((person) => (
                <li key={person.id}>
                  <Link to={`/people/${person.id}`} className="flex min-h-16 items-center gap-3 px-4 py-2 hover:bg-soft">
                    <span aria-hidden className="flex size-10 shrink-0 items-center justify-center rounded-full bg-accent/10 font-semibold text-accent">
                      {person.full_name.slice(0, 1)}
                    </span>
                    <span className="min-w-0 flex-1 sm:grid sm:grid-cols-2 sm:items-center sm:gap-3">
                      <span className="block truncate font-semibold">{person.full_name}</span>
                      <bdi dir="ltr" className="block truncate text-sm text-muted rtl:text-end">{person.work_email}</bdi>
                    </span>
                    <Icon name="chevron" className="size-4 text-muted" />
                  </Link>
                </li>
              ))}
            </ul>
          )
        }}
      </Loaded>
      {people.hasNextPage && <Button onClick={() => void people.fetchNextPage()} disabled={people.isFetchingNextPage}>{t.more}</Button>}
    </>
  )
}

export const kinds = ['permanent', 'fixed_term', 'intern', 'contractor'] as const

export function NewEmployeePage() {
  const { t } = useI18n()
  const me = useSignedIn()
  const navigate = useNavigate()
  const add = useAddEmployee()
  const choices = useChoices()
  const { fields, problem, submit } = useForm(add, (text) =>
    add.mutate(
      {
        full_name: text('full_name'),
        work_email: text('work_email'),
        hire_date: text('hire_date'),
        department_id: text('department_id') || null,
        position_id: text('position_id') || null,
        manager_id: text('manager_id') || null,
        contract: text('salary') ? { kind: text('kind') as Schemas['ContractKind'], salary_minor: toMinor(text('salary'), me.company.currency_decimals) } : null,
      },
      {
        onSuccess: (employee) => {
          toast(t.saved)
          void navigate(`/people/${employee.id}`, { replace: true })
        },
      },
    ),
  )
  return (
    <>
      <Heading title={t.addEmployee} />
      <form onSubmit={submit} noValidate className="card space-y-6 p-4 sm:p-6">
        <Alert>{problem}</Alert>
        <div className="grid gap-4 sm:grid-cols-2">
          <Field name="full_name" label={t.fullName} error={fields.full_name} />
          <Field name="work_email" type="email" dir="ltr" label={t.workEmail} error={fields.work_email} />
          <Field name="hire_date" type="date" label={t.hireDate} defaultValue={me.company.today} error={fields.hire_date} />
        </div>
        <Loaded query={choices}>
          {(data) => (
            <div className="grid gap-4 sm:grid-cols-2">
              <JobChoices choices={data} fields={fields} />
            </div>
          )}
        </Loaded>
        <fieldset className="grid gap-4 sm:grid-cols-2">
          <legend className="mb-3 font-semibold text-accent">{t.firstContract}</legend>
          <Select name="kind" label={t.kind}>{kinds.map((kind) => <option key={kind} value={kind}>{t.kinds[kind]}</option>)}</Select>
          <Field name="salary" inputMode="decimal" dir="ltr" label={`${t.salary} (${me.company.currency})`} hint={t.optionalSalary} error={fields.salary_minor} />
        </fieldset>
        <div className="flex justify-end gap-2">
          <ButtonLink to="/people">{t.cancel}</ButtonLink>
          <Button type="submit" look="primary" disabled={add.isPending}>{t.save}</Button>
        </div>
      </form>
    </>
  )
}
