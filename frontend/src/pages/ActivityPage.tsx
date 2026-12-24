import { Link } from 'react-router'
import { useSignedIn } from '../api/auth'
import type { Schemas } from '../api/client'
import { usePages } from '../api/employees'
import { formatTime, useI18n } from '../i18n'
import { Button, Empty, Heading, Loaded, textLink } from '../ui'

export function ActivityPage() {
  const { t, locale } = useI18n()
  const { company } = useSignedIn()
  const log = usePages<Schemas['AuditEntry']>('/audit')
  return (
    <>
      <Heading title={t.activity} />
      <Loaded query={log}>
        {({ pages }) => {
          const entries = pages.flatMap((page) => page.items)
          if (!entries.length) return <Empty>{t.noActivity}</Empty>
          return (
            <ul className="card divide-y divide-line">
              {entries.map((entry) => (
                <li key={entry.id} className="flex flex-col gap-1 p-4 sm:flex-row sm:justify-between sm:gap-4">
                  <div className="min-w-0">
                    <p>
                      <span className="font-semibold">{t.actions[entry.action] ?? entry.action}</span>
                      {entry.employee_id && <> · <Link to={`/people/${entry.employee_id}`} className={textLink}>{entry.employee}</Link></>}
                    </p>
                    <p className="truncate text-sm text-muted">
                      <bdi dir="ltr">{entry.actor}</bdi>
                      {entry.fields.length > 0 && ` · ${entry.fields.map((field) => t.fields[field] ?? field).join(locale === 'ar' ? '، ' : ', ')}`}
                    </p>
                  </div>
                  <time dateTime={entry.at} className="shrink-0 text-sm text-muted">{formatTime(entry.at, locale, company.time_zone)}</time>
                </li>
              ))}
            </ul>
          )
        }}
      </Loaded>
      {log.hasNextPage && <Button onClick={() => void log.fetchNextPage()}>{t.more}</Button>}
    </>
  )
}
