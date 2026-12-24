import { useState, type ReactNode } from 'react'
import { Link, useNavigate, useParams } from 'react-router'
import { useForgot, useLink, useSetup, useSignIn, useUseLink } from '../api/auth'
import { fill, useI18n } from '../i18n'
import { Alert, Button, ButtonLink, Field, LanguageSwitch, Logo, Select, Skeleton, textLink, toast, useErrorText, useForm } from '../ui'
import { WorkDays } from './LeaveSettings'

function Page({ title, intro, wide, children }: { title: string; intro?: string; wide?: boolean; children: ReactNode }) {
  const { t } = useI18n()
  return (
    <div className="mx-auto flex min-h-dvh w-full max-w-2xl flex-col px-4">
      <header className="flex items-center justify-between py-3">
        <Logo />
        <LanguageSwitch />
      </header>
      <main className={`m-auto w-full py-6 ${wide ? '' : 'max-w-sm'}`}>
        <section className="card p-5 sm:p-7">
          <h1 className="text-2xl font-semibold text-balance">{title}</h1>
          {intro && <p className="mt-1 text-muted">{intro}</p>}
          {children}
        </section>
        <p className="mt-4 text-center text-sm text-muted">{t.tagline}</p>
      </main>
    </div>
  )
}

export function LoginPage({ email }: { email: boolean }) {
  const { t } = useI18n()
  const signIn = useSignIn()
  const { problem, submit } = useForm(signIn, (text) => signIn.mutate({ email: text('email'), password: text('password') }))
  return (
    <Page title={t.signIn} intro={t.signInIntro}>
      <form onSubmit={submit} noValidate className="mt-6 space-y-4">
        <Alert>{problem}</Alert>
        <Field name="email" type="email" label={t.email} autoComplete="username" dir="ltr" />
        <Field name="password" type="password" label={t.password} autoComplete="current-password" dir="ltr" />
        <Button type="submit" look="primary" className="w-full" disabled={signIn.isPending}>
          {signIn.isPending ? t.wait : t.signIn}
        </Button>
        {email && <p className="text-center"><Link to="/forgot" className={textLink}>{t.forgot}</Link></p>}
      </form>
    </Page>
  )
}

export function ForgotPage() {
  const { t } = useI18n()
  const forgot = useForgot()
  const { problem, submit } = useForm(forgot, (text) => forgot.mutate({ email: text('email') }))
  return (
    <Page title={t.forgotTitle} intro={t.forgotIntro}>
      <form onSubmit={submit} noValidate className="mt-6 space-y-4">
        <Alert>{problem}</Alert>
        {forgot.isSuccess ? (
          <p role="status" className="rounded-lg bg-accent/10 px-3 py-2 text-accent">{t.linkSent}</p>
        ) : (
          <>
            <Field name="email" type="email" label={t.email} autoComplete="username" dir="ltr" />
            <Button type="submit" look="primary" className="w-full" disabled={forgot.isPending}>{t.sendLink}</Button>
          </>
        )}
        <p className="text-center"><Link to="/login" className={textLink}>{t.backToSignIn}</Link></p>
      </form>
    </Page>
  )
}

/** Where an invitation or a reset link leads: choose a password. */
export function LinkPage() {
  const { t } = useI18n()
  const { token = '' } = useParams()
  const link = useLink(token)
  const use = useUseLink(token)
  const navigate = useNavigate()
  const errorText = useErrorText()
  const { fields, problem, submit } = useForm(use, (text) =>
    use.mutate({ password: text('password') }, { onSuccess: () => void navigate('/', { replace: true }) }),
  )
  if (link.error) {
    return (
      <Page title={t.resetTitle}>
        <div className="mt-4 space-y-4">
          <Alert>{errorText(link.error)}</Alert>
          <ButtonLink to="/" className="w-full">{t.backToSignIn}</ButtonLink>
        </div>
      </Page>
    )
  }
  if (!link.data) return <Skeleton />
  return (
    <Page title={link.data.purpose === 'invite' ? t.acceptTitle : t.resetTitle} intro={fill(t.forAccount, { email: `\u2066${link.data.email}\u2069` })}>
      <form onSubmit={submit} noValidate className="mt-6 space-y-4">
        <Alert>{problem}</Alert>
        <input type="email" name="username" autoComplete="username" value={link.data.email} readOnly hidden />
        <Field name="password" type="password" label={t.newPassword} hint={t.passwordHint} autoComplete="new-password" dir="ltr" error={fields.password} />
        <Button type="submit" look="primary" className="w-full" disabled={use.isPending}>{use.isPending ? t.wait : t.setPassword}</Button>
      </form>
    </Page>
  )
}

/** How many decimals the browser knows a currency to have, among the three we store. */
const decimalsOf = (currency: string) => {
  const digits = new Intl.NumberFormat('en', { style: 'currency', currency }).resolvedOptions().maximumFractionDigits
  return digits === 0 || digits === 3 ? digits : 2
}

export function SetupPage() {
  const { t, locale } = useI18n()
  const setup = useSetup()
  const [currency, setCurrency] = useState('USD')
  const [decimals, setDecimals] = useState(2)
  const zone = Intl.DateTimeFormat().resolvedOptions().timeZone
  const zones = [...new Set([zone, 'UTC', ...Intl.supportedValuesOf('timeZone')])]
  const currencies = new Intl.DisplayNames([locale], { type: 'currency' })

  const { fields, problem, submit } = useForm(setup, (text, data) => {
    setup.mutate(
      {
        company_name: text('company_name'),
        time_zone: text('time_zone'),
        currency,
        currency_decimals: decimals,
        work_days: data.getAll('work_days').map(Number),
        email: text('email'),
        password: text('password'),
      },
      { onSuccess: () => toast(t.created) },
    )
  })

  return (
    <Page title={t.setupTitle} intro={t.setupIntro} wide>
      <form onSubmit={submit} noValidate className="mt-6 space-y-6">
        <Alert>{problem}</Alert>
        <fieldset className="grid gap-4 sm:grid-cols-2">
          <legend className="mb-3 font-semibold text-accent">{t.company}</legend>
          <div className="sm:col-span-2">
            <Field name="company_name" label={t.companyName} autoComplete="organization" error={fields.company_name} />
          </div>
          <div className="sm:col-span-2">
            <Select name="time_zone" label={t.timeZone} defaultValue={zone} error={fields.time_zone}>
              {zones.map((name) => <option key={name}>{name}</option>)}
            </Select>
          </div>
          <Select
            label={t.currency}
            value={currency}
            error={fields.currency}
            onChange={(event) => {
              setCurrency(event.target.value)
              setDecimals(decimalsOf(event.target.value))
            }}
          >
            {Intl.supportedValuesOf('currency').map((code) => (
              <option key={code} value={code}>{`${code} - ${currencies.of(code)}`}</option>
            ))}
          </Select>
          <Select label={t.decimals} value={decimals} onChange={(event) => setDecimals(Number(event.target.value))} error={fields.currency_decimals}>
            {[0, 2, 3].map((count) => <option key={count}>{count}</option>)}
          </Select>
          <div className="sm:col-span-2">
            <WorkDays defaultValue={[1, 2, 3, 4, 7]} error={fields.work_days} />
          </div>
        </fieldset>
        <fieldset className="grid gap-4 sm:grid-cols-2">
          <legend className="mb-3 font-semibold text-accent">{t.yourAccount}</legend>
          <Field name="email" type="email" label={t.email} autoComplete="username" dir="ltr" error={fields.email} />
          <Field name="password" type="password" label={t.password} hint={t.passwordHint} autoComplete="new-password" dir="ltr" error={fields.password} />
        </fieldset>
        <Button type="submit" look="primary" className="w-full" disabled={setup.isPending}>
          {setup.isPending ? t.wait : t.create}
        </Button>
      </form>
    </Page>
  )
}
