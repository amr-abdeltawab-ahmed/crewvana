import { useEffect, useRef, useState } from 'react'
import { useSignedIn } from '../api/auth'
import type { Schemas } from '../api/client'
import { useHolidays } from '../api/leave'
import { useAway } from '../api/leaveRequests'
import { addMonths, halves, monthDays, weekday } from '../api/month'
import { named } from '../api/organisation'
import { formatDate, useI18n } from '../i18n'
import { Badge, Button, ButtonLink, Heading, Icon, Loaded } from '../ui'
import { useWhen } from './LeaveRequests'

type Away = Schemas['Away']

/** Told apart by fill and outline and by sign, not by colour. */
const looks = (status: string) => (status === 'approved' ? 'bg-accent text-on-accent' : 'border-2 border-dashed border-accent text-accent')
const Sign = ({ status }: { status: string }) => (status === 'approved' ? <Icon name="check" className="size-3" /> : <span aria-hidden>?</span>)

export function LeaveCalendarPage() {
  const { t, locale } = useI18n()
  const { company } = useSignedIn()
  const now = company.today.slice(0, 7)
  const [month, setMonth] = useState(now)
  // Counts the presses of "Today", which scrolls there also when the month is already shown.
  const [asked, setAsked] = useState(0)
  const days = monthDays(month)
  const away = useAway(days[0], days[days.length - 1])
  const holidays = useHolidays(Number(month.slice(0, 4)))
  const title = formatDate(`${month}-01`, locale, { month: 'long', year: 'numeric' })
  return (
    <>
      <Heading title={t.teamCalendar} intro={t.calendarIntro}>
        <ButtonLink to="/leave">{t.leave}</ButtonLink>
      </Heading>
      <div className="flex flex-wrap items-center gap-2">
        <Button aria-label={t.previousMonth} onClick={() => setMonth(addMonths(month, -1))}><Icon name="chevron" className="size-4 rotate-180" /></Button>
        <h2 aria-live="polite" className="min-w-36 text-center font-semibold">{title}</h2>
        <Button aria-label={t.nextMonth} onClick={() => setMonth(addMonths(month, 1))}><Icon name="chevron" className="size-4" /></Button>
        <Button onClick={() => { setMonth(now); setAsked(asked + 1) }}>{t.today}</Button>
      </div>
      <Loaded
        query={{
          data: away.data && holidays.data && { away: away.data, holidays: holidays.data },
          error: away.error ?? holidays.error,
          refetch: () => Promise.all([away.refetch(), holidays.refetch()]),
        }}
      >
        {(data) => <Month key={month} title={title} days={days} asked={asked} {...data} />}
      </Loaded>
    </>
  )
}

function Month({ title, days, asked, away, holidays }: { title: string; days: string[]; asked: number; away: Away[]; holidays: Schemas['Holiday'][] }) {
  const { t, locale } = useI18n()
  const { company, employee_id } = useSignedIn()
  const when = useWhen()
  const todayRef = useRef<HTMLDivElement>(null)
  useEffect(() => { todayRef.current?.scrollIntoView({ inline: 'center', block: 'nearest' }) }, [asked])

  const holiday = new Map(holidays.map((item) => [item.day, named(locale, item.name, item.name_ar)]))
  const off = (day: string) => holiday.has(day) || !company.work_days.includes(weekday(day))
  // One row each, one's own first.
  const rows = [...new Map(away.map((item) => [item.employee_id, item.employee]))].sort(
    ([a, first], [b, second]) => Number(b === employee_id) - Number(a === employee_id) || first.localeCompare(second, locale),
  )
  const columns = { gridTemplateColumns: `7rem repeat(${days.length}, minmax(2.25rem, 1fr))` }
  const name = 'sticky start-0 z-[1] truncate border-e border-line bg-surface px-2'
  const status = (item: Away) => t.requestStatus[item.status] ?? item.status
  const type = (item: Away) => named(locale, item.leave_type, item.leave_type_ar)

  const block = (item: Away | undefined, half: 'whole' | 'first' | 'second') => {
    const size = half === 'whole' ? 'basis-full' : 'basis-1/2'
    if (!item) return <span className={size} />
    const part = { whole: t.wholeDay, first: t.morning, second: t.afternoon }[half]
    const label = [part, status(item), type(item)].filter(Boolean).join(', ')
    return (
      <span data-status={item.status} data-half={half} title={label} className={`flex min-w-0 items-center justify-center rounded text-xs font-semibold ${size} ${looks(item.status)}`}>
        <Sign status={item.status} />
        <span className="sr-only">{label}</span>
      </span>
    )
  }

  return (
    <>
      {/* Its own width does not stretch the page: it scrolls inside, also by the arrow keys.
          `relative` keeps the hidden words for screen readers inside it too. */}
      <div role="table" aria-label={title} tabIndex={0} className="card relative overflow-x-auto [contain:inline-size]">
        <div className="w-max min-w-full">
          <div role="row" className="grid border-b border-line text-center text-xs" style={columns}>
            <div role="columnheader" className={`${name} flex items-end py-1 text-start font-semibold`}>{t.person}</div>
            {days.map((day) => (
              <div key={day} role="columnheader" data-date={day} ref={day === company.today ? todayRef : undefined} aria-current={day === company.today ? 'date' : undefined} title={holiday.get(day)} className={`py-1 aria-[current]:font-semibold aria-[current]:text-accent aria-[current]:underline ${off(day) ? 'text-muted hatched' : ''}`}>
                <span className="block truncate" aria-hidden>{formatDate(day, locale, { weekday: 'narrow' })}</span>
                <span className="block">{Number(day.slice(8))}</span>
                <span className="sr-only">{holiday.get(day) ?? (off(day) && t.off)}{day === company.today && `, ${t.today}`}</span>
              </div>
            ))}
          </div>
          {rows.map(([id, employee]) => {
            const leaves = away.filter((item) => item.employee_id === id)
            return (
              <div key={id} role="row" data-employee={id} className="grid border-b border-line last:border-b-0" style={columns}>
                <div role="rowheader" title={employee} className={`${name} py-2 text-sm font-semibold`}><span dir="auto" className="block truncate">{employee}</span></div>
                {days.map((day) => {
                  const [first, second] = [0, 1].map((half) => (off(day) ? undefined : leaves.find((item) => halves(item, day)[half])))
                  return (
                    <div key={day} role="cell" data-date={day} className={`flex min-h-10 gap-px p-0.5 ${off(day) ? 'hatched' : ''}`}>
                      {first && first === second ? block(first, 'whole') : <>{block(first, 'first')}{block(second, 'second')}</>}
                    </div>
                  )
                })}
              </div>
            )
          })}
        </div>
      </div>
      <ul aria-label={t.legend} className="flex flex-wrap gap-x-4 gap-y-2 text-sm">
        {['approved', 'pending'].map((item) => (
          <li key={item} className="flex items-center gap-2">
            <span aria-hidden className={`flex size-5 items-center justify-center rounded text-xs font-semibold ${looks(item)}`}><Sign status={item} /></span>{t.requestStatus[item]}
          </li>
        ))}
        <li className="flex items-center gap-2"><span aria-hidden className="size-5 rounded border border-line"><span className="block h-full w-1/2 rounded-s bg-accent" /></span>{t.halfLegend}</li>
        <li className="flex items-center gap-2"><span aria-hidden className="size-5 rounded border border-line hatched" />{t.offLegend}</li>
      </ul>
      {days.some((day) => holiday.has(day)) && (
        <ul aria-label={t.holidays} className="space-y-1 text-sm text-muted">
          {days.filter((day) => holiday.has(day)).map((day) => <li key={day}>{formatDate(day, locale, { day: 'numeric', month: 'short' })}: <bdi>{holiday.get(day)}</bdi></li>)}
        </ul>
      )}
      <section className="space-y-3">
        <h2 className="font-semibold">{t.leaveThisMonth}</h2>
        {away.length === 0 ? (
          <p className="card p-4 text-muted">{t.nobodyAway}</p>
        ) : (
          <ul className="card divide-y divide-line">
            {away.map((item, i) => (
              <li key={i} className="flex flex-wrap items-center justify-between gap-2 p-4">
                <div className="min-w-0 break-words">
                  <p className="font-semibold"><bdi>{item.employee}</bdi></p>
                  <p className="text-sm text-muted">{when(item)}{type(item) && <> · <bdi>{type(item)}</bdi></>}</p>
                </div>
                <Badge>{status(item)}</Badge>
              </li>
            ))}
          </ul>
        )}
      </section>
    </>
  )
}
