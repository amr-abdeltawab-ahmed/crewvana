import { useSignedIn } from '../api/auth'
import type { Schemas } from '../api/client'
import { days } from '../api/leave'
import { named } from '../api/organisation'
import { usePaged, usePayslipPdf } from '../api/payroll'
import { fill, formatDate, money, useI18n, type Locale } from '../i18n'
import { Alert, Badge, Button, Empty, Heading, Icon, Loaded, useErrorText } from '../ui'

type Payslip = Schemas['Payslip']

/** In the company's currency, unless a frozen payslip says otherwise. */
export function Money({ minor, currency, decimals }: { minor: number; currency?: string; decimals?: number }) {
  const { locale } = useI18n()
  const { company } = useSignedIn()
  // The text says its own direction: Arabic formatting opens with a mark that says so.
  return <bdi>{money(minor, currency ?? company.currency, decimals ?? company.currency_decimals, locale)}</bdi>
}

/** "2027-03" as "March 2027". */
export const monthName = (period: string, locale: Locale) => formatDate(`${period}-01`, locale, { month: 'long', year: 'numeric' })

/** One payslip, closed until asked for. */
export function PayslipRow({ payslip, title }: { payslip: Payslip; title: string }) {
  const { t, locale } = useI18n()
  const pdf = usePayslipPdf()
  const errorText = useErrorText()
  const amount = (minor: number) => <Money minor={minor} currency={payslip.currency} decimals={payslip.currency_decimals} />
  const row = (label: string, minor: number, className = '') => (
    <div className={`flex justify-between gap-3 py-1 ${className}`}>
      <dt className="min-w-0 break-words"><bdi>{label}</bdi></dt>
      <dd className="shrink-0">{amount(minor)}</dd>
    </div>
  )
  const lines = (kind: Schemas['PayKind']) =>
    payslip.lines.filter((line) => line.kind === kind).map((line, i) => <div key={i}>{row(named(locale, line.label, line.label_ar), line.amount_minor)}</div>)
  const position = named(locale, payslip.position_title, payslip.position_title_ar)
  return (
    <li className="px-4 py-2">
      <details className="group">
        <summary className="flex min-h-11 cursor-pointer flex-wrap items-center gap-2">
          <Icon name="chevron" className="size-4 text-muted ltr:group-open:rotate-90 rtl:group-open:-rotate-90" />
          <span className="min-w-36 flex-1 font-semibold break-words"><bdi>{title}</bdi></span>
          {payslip.status === 'draft' && <Badge>{t.draft}</Badge>}
          <span className="ms-auto font-semibold">{amount(payslip.net_minor)}</span>
        </summary>
        <div className="space-y-3 py-2 text-sm">
          <p className="text-muted">
            {position && <><bdi>{position}</bdi> · </>}
            {fill(t.paidDays, { paid: days(payslip.paid_half_days), all: days(payslip.period_half_days) })}
            {payslip.unpaid_half_days > 0 && ` · ${fill(t.unpaidDays, { days: days(payslip.unpaid_half_days) })}`}
          </p>
          <dl>
            {lines('earning')}
            {row(t.gross, payslip.gross_minor, 'border-t border-line font-semibold')}
            {lines('deduction')}
            {row(t.totalDeductions, payslip.deductions_minor, 'border-t border-line font-semibold')}
            {row(t.net, payslip.net_minor, 'border-t border-line text-base font-semibold')}
          </dl>
          <Alert>{errorText(pdf.error)}</Alert>
          <Button disabled={pdf.isPending} aria-label={`${t.downloadPdf}: ${title}`} onClick={() => pdf.mutate(payslip)}>{t.downloadPdf}</Button>
        </div>
      </details>
    </li>
  )
}

/** One's own without an id. */
export function PayslipList({ employee }: { employee?: string }) {
  const { t, locale } = useI18n()
  const payslips = usePaged<Payslip>('/payslips', employee)
  const errorText = useErrorText()
  return (
    <>
      <Loaded query={payslips}>
        {({ pages }) => {
          const items = pages.flatMap((page) => page.items)
          if (!items.length) return <Empty>{t.noPayslips}</Empty>
          return (
            <ul className="card divide-y divide-line">
              {items.map((payslip) => <PayslipRow key={payslip.id} payslip={payslip} title={monthName(payslip.period, locale)} />)}
            </ul>
          )
        }}
      </Loaded>
      <Alert>{payslips.data && errorText(payslips.error)}</Alert>
      {payslips.hasNextPage && <Button disabled={payslips.isFetchingNextPage} onClick={() => void payslips.fetchNextPage()}>{t.more}</Button>}
    </>
  )
}

export function PayslipsPage() {
  const { t } = useI18n()
  return (
    <>
      <Heading title={t.payslips} intro={t.payslipsIntro} />
      <PayslipList />
    </>
  )
}
