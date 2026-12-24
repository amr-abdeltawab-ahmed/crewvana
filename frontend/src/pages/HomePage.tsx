import type { Schemas } from '../api/client'
import { fill, formatDate, useI18n, week, weekdayName } from '../i18n'
import { Badge, ButtonLink } from '../ui'
import { Approvals } from './LeaveRequests'

export function HomePage({ me }: { me: Schemas['Me'] }) {
  const { t, locale } = useI18n()
  const { company } = me
  const currency = new Intl.DisplayNames([locale], { type: 'currency' }).of(company.currency)

  return (
    <>
      <div>
        <p className="text-muted">{formatDate(company.today, locale, { dateStyle: 'full' })}</p>
        <h1 className="text-3xl font-semibold text-balance">{company.name}</h1>
        <p className="mt-1 text-muted">
          {fill(t.signedInAs, { email: `\u2066${me.email}\u2069` })}
        </p>
        <p className="mt-3 flex flex-wrap items-center gap-2">
          {me.is_admin && <Badge>{t.admin}</Badge>}
          {me.is_hr && <Badge>{t.hr}</Badge>}
          {me.employee_id && <ButtonLink to={`/people/${me.employee_id}`}>{t.myRecord}</ButtonLink>}
        </p>
      </div>

      <Approvals />
      <section className="card p-3 sm:p-5">
        <h2 className="font-semibold">{t.thisWeek}</h2>
        <ul className="mt-3 grid grid-cols-7 gap-1 sm:gap-2">
          {week(company.today, company.work_days).map(({ date, day, works }) => (
            <li key={date} aria-current={date === company.today ? 'date' : undefined} className="group min-w-0 text-center">
              <span className="block truncate text-[0.6875rem] text-muted sm:text-xs group-aria-[current]:font-semibold group-aria-[current]:text-accent" title={weekdayName(day, locale, 'long')}>
                {weekdayName(day, locale, locale === 'ar' ? 'long' : 'short')}
              </span>
              <span className={`mt-1 flex h-14 items-center justify-center rounded-lg border font-semibold group-aria-[current]:border-2 group-aria-[current]:border-accent ${works ? 'border-transparent bg-accent/10' : 'border-line text-muted hatched'}`}>
                {Number(date.slice(8))}
              </span>
              <span className="sr-only">{works ? t.working : t.off}{date === company.today && `, ${t.today}`}</span>
            </li>
          ))}
        </ul>
      </section>

      <dl className="card grid divide-y divide-line sm:grid-cols-2 sm:divide-y-0">
        {[
          [t.timeZone, <bdi dir="ltr">{company.time_zone}</bdi>],
          [t.currency, `${currency} (${company.currency})`],
        ].map(([label, value], i) => (
          <div key={i} className="p-4 sm:p-5">
            <dt className="text-sm text-muted">{label}</dt>
            <dd className="font-semibold">{value}</dd>
          </div>
        ))}
      </dl>
    </>
  )
}
