import { useState } from 'react'
import { Link } from 'react-router'
import type { Schemas } from '../api/client'
import { named, useChart } from '../api/organisation'
import { fill, useI18n } from '../i18n'
import { Button, Empty, Heading, Icon, Loaded } from '../ui'

type Person = Schemas['DirectoryEntry']
/** Who reports to each manager; those without one are under "". */
type Reports = Map<string, Person[]>

export function OrgPage() {
  const { t } = useI18n()
  const chart = useChart()
  return (
    <>
      <Heading title={t.org} intro={t.orgIntro} />
      <Loaded query={chart}>
        {(people) => {
          if (!people.length) return <Empty>{t.noPeople}</Empty>
          const reports: Reports = new Map()
          for (const person of people) {
            const manager = person.manager_id ?? ''
            reports.set(manager, [...(reports.get(manager) ?? []), person])
          }
          return (
            <ul aria-label={t.org} className="card space-y-1 p-2 sm:p-4">
              {reports.get('')?.map((person) => <Node key={person.id} person={person} reports={reports} />)}
            </ul>
          )
        }}
      </Loaded>
    </>
  )
}

function Node({ person, reports }: { person: Person; reports: Reports }) {
  const { t, locale } = useI18n()
  const [open, setOpen] = useState(true)
  const under = reports.get(person.id)
  const role = [named(locale, person.position, person.position_ar), named(locale, person.department, person.department_ar)].filter(Boolean).join(' · ')
  return (
    <li>
      <div className="flex items-center gap-1">
        <Link to={`/people/${person.id}`} className="flex min-h-12 min-w-0 flex-1 flex-col justify-center rounded-lg px-2 py-1 hover:bg-soft">
          <span className="font-semibold break-words">{person.full_name}</span>
          {role && <span className="text-sm break-words text-muted">{role}</span>}
        </Link>
        {under && (
          <Button look="ghost" className="min-w-11 gap-1 px-2!" aria-expanded={open} aria-label={fill(t.reportsOf, { name: person.full_name, count: String(under.length) })} onClick={() => setOpen(!open)}>
            <span className="text-sm">{under.length}</span>
            <Icon name="chevron" className={`size-4 ${open ? 'rotate-90 rtl:-rotate-90' : ''}`} />
          </Button>
        )}
      </div>
      {under && open && (
        <ul className="ms-3 space-y-1 border-s border-line ps-2 sm:ms-5 sm:ps-3">
          {under.map((report) => <Node key={report.id} person={report} reports={reports} />)}
        </ul>
      )}
    </li>
  )
}
