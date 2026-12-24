import { useEffect, useId, useRef, useSyncExternalStore, type ComponentProps, type FormEvent, type ReactNode } from 'react'
import { Link, NavLink, useLocation } from 'react-router'
import { useMe, useSignOut, useSwitchLocale } from './api/auth'
import { ApiError } from './api/client'
import { useI18n } from './i18n'

const looks = {
  primary: 'bg-accent text-on-accent shadow-sm hover:brightness-110',
  plain: 'border border-line bg-surface hover:border-muted hover:bg-soft',
  ghost: 'text-muted hover:bg-soft hover:text-ink',
}
export const textLink = 'font-semibold text-accent underline-offset-4 hover:underline'
const button =
  'inline-flex min-h-11 cursor-pointer items-center justify-center gap-2 rounded-lg px-4 font-semibold disabled:cursor-not-allowed disabled:opacity-50 motion-safe:transition motion-safe:active:scale-[0.98]'
const control =
  'mt-1 min-h-11 w-full rounded-lg border border-line bg-surface px-3 text-start hover:border-muted aria-invalid:border-alert motion-safe:transition-colors [&[type=file]]:py-2 file:me-3 file:rounded-md file:bg-soft file:px-2 file:font-semibold'

export function ButtonLink({ look = 'plain', className = '', ...props }: ComponentProps<typeof Link> & { look?: keyof typeof looks }) {
  return <Link className={`${button} ${looks[look]} ${className}`} {...props} />
}

export function Button({ look = 'plain', className = '', ...props }: ComponentProps<'button'> & { look?: keyof typeof looks }) {
  return <button type="button" className={`${button} ${looks[look]} ${className}`} {...props} />
}

const icons = {
  payslip: 'M6 3h12v18l-3-2-3 2-3-2-3 2zM9 8h6M9 12h6',
  payroll: 'M3 7h18v12H3zM3 11h18M16 15h2',
  home: 'M4 11l8-7 8 7v9h-5v-6H9v6H4z',
  globe: 'M12 21a9 9 0 1 1 0-18 9 9 0 0 1 0 18zM3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18',
  logout: 'M10 5H5v14h5M15 8l4 4-4 4M19 12H9',
  check: 'M5 12.5l4.5 4.5L19 7.5',
  alert: 'M12 4l9 16H3zM12 10v4M12 17h.01',
  people: 'M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM3 20c0-3.3 2.7-6 6-6s6 2.700 6 6M16 4.5a3.500 3.500 0 0 1 0 6.500M18 14.500c1.8.9 3 2.900 3 5.500',
  org: 'M9 4h6v4H9zM3 16h6v4H3zM15 16h6v4h-6zM12 8v4M6 16v-4h12v4',
  calendar: 'M4 6h16v14H4zM4 10h16M8 4v4M16 4v4',
  more: 'M5 12h.01M12 12h.01M19 12h.01',
  activity: 'M3 12h4l3-8 4 16 3-8h4',
  settings: 'M4 7h10M18 7h2M4 17h2M10 17h10M16 5v4M8 15v4',
  chevron: 'M9 5l7 7-7 7',
  plus: 'M12 5v14M5 12h14',
  bell: 'M6 16v-5a6 6 0 0 1 12 0v5l2 2H4zM10 21h4',
}

/** A line drawing that takes the colour of the text. The way out points left in Arabic. */
export function Icon({ name, className = 'size-5' }: { name: keyof typeof icons; className?: string }) {
  return (
    <svg viewBox="0 0 24 24" aria-hidden fill="none" stroke="currentColor" strokeWidth="1.75" strokeLinecap="round" strokeLinejoin="round" className={`shrink-0 ${name === 'logout' || name === 'chevron' ? 'rtl:-scale-x-100' : ''} ${className}`}>
      <path d={icons[name]} />
    </svg>
  )
}

export function Logo() {
  return (
    <span className="flex items-center gap-2 text-lg font-semibold">
      <img src="/icon.svg" alt="" className="size-8" />
      <bdi dir="ltr">Crewvana</bdi>
    </span>
  )
}

export function LanguageSwitch() {
  const { t, locale } = useI18n()
  const switchTo = useSwitchLocale()
  const other = locale === 'ar' ? 'en' : 'ar'
  return (
    <Button look="ghost" lang={other} onClick={() => switchTo(other)}>
      <Icon name="globe" />
      {t.language}
    </Button>
  )
}

interface Labelled {
  label: string
  hint?: string
  error?: string
}

function Labelled({ label, hint, error, children }: Labelled & { children: (props: object) => ReactNode }) {
  const id = useId()
  const note = error ?? hint
  return (
    <div>
      <label htmlFor={id} className="block text-sm font-semibold">{label}</label>
      {children({ id, 'aria-invalid': error !== undefined, 'aria-describedby': note && `${id}-note`, className: control })}
      {note && <p id={`${id}-note`} className={`mt-1 text-sm ${error ? 'text-alert' : 'text-muted'}`}>{note}</p>}
    </div>
  )
}

export function Field({ label, hint, error, ...props }: Labelled & ComponentProps<'input'>) {
  return <Labelled {...{ label, hint, error }}>{(a) => <input {...a} {...props} />}</Labelled>
}

export function Select({ label, hint, error, ...props }: Labelled & ComponentProps<'select'>) {
  return <Labelled {...{ label, hint, error }}>{(a) => <select {...a} {...props} />}</Labelled>
}

/** A problem the person should know about. Renders nothing without a message. */
export function Alert({ children }: { children?: ReactNode }) {
  if (!children) return null
  return (
    <p role="alert" className="flex items-start gap-2 rounded-lg border border-alert/30 bg-alert/10 px-3 py-2 text-sm text-alert">
      <Icon name="alert" /><span className="min-w-0">{children}</span>
    </p>
  )
}

/** The server words its own errors; without an answer we say what we know. */
export function useErrorText() {
  const { t } = useI18n()
  return (error: unknown) => {
    if (!error) return undefined
    return (error instanceof ApiError && error.message) || t.offline
  }
}

export function Badge({ children }: { children: ReactNode }) {
  return <span className="rounded-full bg-accent/10 px-3 py-1 text-sm font-semibold text-accent">{children}</span>
}

/** The shape of what is coming, for the eye; the words are for screen readers. */
export function Skeleton() {
  const { t } = useI18n()
  return (
    <div role="status" className="mx-auto w-full max-w-md space-y-3 p-6">
      <span className="sr-only">{t.loading}</span>
      {['h-12', 'h-40', 'h-12'].map((height, i) => <div key={i} className={`rounded-xl bg-soft motion-safe:animate-pulse ${height}`} />)}
    </div>
  )
}

let message = ''
const listeners = new Set<() => void>()

function show(next: string) {
  message = next
  listeners.forEach((listener) => listener())
}

/** Says that something was done, for a few seconds. Problems stay on the page, as alerts. */
export function toast(text: string) {
  show(text)
  setTimeout(() => show(''), 4000)
}

export function Toaster() {
  const shown = useSyncExternalStore(
    (listener) => {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
    () => message,
  )
  return (
    <div role="status" className="pointer-events-none fixed inset-x-4 bottom-20 md:bottom-6 z-20 flex justify-center">
      {shown && (
        <p className="card flex items-center gap-2 px-4 py-3 text-sm font-semibold shadow-lg motion-safe:animate-enter">
          <Icon name="check" className="size-5 text-accent" />{shown}
        </p>
      )}
    </div>
  )
}

export function Check({ label, ...props }: ComponentProps<'input'> & { label: string }) {
  return (
    <label className="flex min-h-11 cursor-pointer items-center gap-3 text-sm font-semibold">
      <input type="checkbox" className="size-5 shrink-0 accent-accent" {...props} />
      {label}
    </label>
  )
}

/**
 * A form that sends its fields to a mutation. Errors come back worded in the language of the
 * request, so switching language clears them.
 */
export function useForm(mutation: { error: Error | null; reset: () => void }, send: (text: (name: string) => string, data: FormData) => void) {
  const { locale } = useI18n()
  const errorText = useErrorText()
  const { error, reset } = mutation
  useEffect(() => reset(), [locale, reset])
  return {
    fields: error instanceof ApiError ? error.fields : {},
    problem: errorText(error),
    submit: (event: FormEvent<HTMLFormElement>) => {
      event.preventDefault()
      const data = new FormData(event.currentTarget)
      send((name) => String(data.get(name) ?? ''), data)
    },
  }
}

/** Loading and failure of a query; the children see only data. */
export function Loaded<T>({ query, children }: { query: { data?: T; error: Error | null; refetch: () => unknown }; children: (data: T) => ReactNode }) {
  const { t } = useI18n()
  const errorText = useErrorText()
  // No longer allowed to see it, or it is gone: what was read before is not shown.
  const gone = query.error instanceof ApiError && [401, 403, 404].includes(query.error.status)
  if (query.data !== undefined && !gone) return children(query.data)
  if (!query.error) return <Skeleton />
  return (
    <div className="space-y-3">
      <Alert>{errorText(query.error)}</Alert>
      <Button onClick={() => void query.refetch()}>{t.retry}</Button>
    </div>
  )
}

export function Empty({ children, action }: { children: ReactNode; action?: ReactNode }) {
  return (
    <div className="card flex flex-col items-center gap-4 px-4 py-12 text-center">
      <span className="rounded-full bg-accent/10 p-4 text-accent"><Icon name="people" className="size-7" /></span>
      <p className="max-w-sm text-muted">{children}</p>
      {action}
    </div>
  )
}

export function Heading({ title, intro, children }: { title: ReactNode; intro?: ReactNode; children?: ReactNode }) {
  return (
    <div className="flex flex-wrap items-end justify-between gap-3">
      <div className="min-w-0">
        <h1 className="text-2xl font-semibold text-balance sm:text-3xl">{title}</h1>
        {intro && <p className="mt-1 text-muted">{intro}</p>}
      </div>
      {children}
    </div>
  )
}

/** A modal form. Escape and the cancel button close it. */
export function Dialog({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => ref.current?.showModal(), [])
  return (
    <dialog ref={ref} onClose={onClose} aria-label={title} className="m-auto w-[min(30rem,calc(100%-2rem))] rounded-xl border border-line bg-surface p-5 text-ink backdrop:bg-black/50 motion-safe:animate-enter">
      <h2 className="mb-4 text-xl font-semibold">{title}</h2>
      {children}
    </dialog>
  )
}

const tab = 'flex min-h-11 items-center gap-3 rounded-lg px-3 font-semibold text-muted hover:bg-soft aria-[current]:bg-accent/10 aria-[current]:text-accent'
const inBarLook = 'max-md:flex-1 max-md:flex-col max-md:justify-center max-md:gap-0 max-md:rounded-none max-md:px-1 max-md:py-1 max-md:text-center max-md:text-xs'

function PageLink({ to, icon, label, className = '' }: { to: string; icon: keyof typeof icons; label: string; className?: string }) {
  return (
    <NavLink to={to} end={to === '/'} className={`${tab} ${className}`}>
      <Icon name={icon} />{label}
    </NavLink>
  )
}

/** The signed-in frame: a side bar on wide screens; top and bottom bars on phones. */
export function Shell({ bell, children }: { bell: ReactNode; children: ReactNode }) {
  const { t } = useI18n()
  const me = useMe().data
  const signOut = useSignOut()
  const errorText = useErrorText()
  const page = (to: string, icon: keyof typeof icons, label: string) => ({ to, icon, label })
  const pages = [
    page('/', 'home', t.home),
    page('/leave', 'calendar', t.leave),
    page('/people', 'people', t.people),
    page('/payslips', 'payslip', t.payslips),
    page('/org', 'org', t.org),
    ...(me?.is_hr ? [page('/payroll', 'payroll', t.payroll)] : []),
    ...(me?.is_admin || me?.is_hr ? [page('/activity', 'activity', t.activity)] : []),
    page('/settings', 'settings', t.settings),
  ]
  // A phone's bar takes the first four and "More".
  const rest = pages.slice(4)
  const { pathname } = useLocation()
  return (
    <div className="min-h-dvh md:grid md:grid-cols-[15rem_1fr]">
      <header className="flex items-center justify-between gap-2 border-b border-line bg-surface px-4 py-2 md:sticky md:top-0 md:h-dvh md:flex-col md:items-stretch md:justify-start md:border-e md:border-b-0 md:py-4">
        <Logo />
        <nav aria-label={t.mainMenu} className="max-md:fixed max-md:inset-x-0 max-md:bottom-0 max-md:z-10 max-md:flex max-md:border-t max-md:border-line max-md:bg-surface md:mt-4 md:space-y-1">
          {pages.map((item, i) => <PageLink key={item.to} {...item} className={i < 4 ? inBarLook : 'max-md:hidden'} />)}
          <button type="button" popoverTarget="more-pages" aria-current={rest.some(({ to }) => pathname.startsWith(to)) || undefined} className={`${tab} ${inBarLook} cursor-pointer md:hidden`}>
            <Icon name="more" />{t.menuMore}
          </button>
          {/* The browser closes it on Escape or a press outside, and gives the focus back to its button. */}
          <div id="more-pages" popover="auto" onClick={(event) => event.currentTarget.hidePopover()} className="card inset-auto end-2 bottom-16 w-56 space-y-1 p-2 text-ink shadow-lg md:hidden">
            {rest.map((item) => <PageLink key={item.to} {...item} />)}
          </div>
        </nav>
        <div className="flex items-center gap-1 max-md:[&>button]:px-2 md:mt-auto md:flex-col md:items-stretch">
          {bell}
          <LanguageSwitch />
          <Button look="ghost" disabled={signOut.isPending} onClick={() => signOut.mutate(undefined, { onSuccess: () => toast(t.signedOut) })}>
            <Icon name="logout" />
            <span className="max-sm:sr-only">{t.signOut}</span>
          </Button>
        </div>
      </header>
      <main className="mx-auto w-full max-w-4xl space-y-6 p-4 max-md:pb-24 md:p-8">
        <Alert>{errorText(signOut.error)}</Alert>
        {children}
      </main>
    </div>
  )
}
