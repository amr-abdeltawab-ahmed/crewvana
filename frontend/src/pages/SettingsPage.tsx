import { useState } from 'react'
import { useChangePassword, useSignedIn } from '../api/auth'
import type { Schemas } from '../api/client'
import { usePages, useSetAccess } from '../api/employees'
import { useI18n } from '../i18n'
import { Alert, Badge, Button, Check, Dialog, Field, Heading, Loaded, toast, useForm } from '../ui'
import { CompanySettings, Holidays, LeaveTypes } from './LeaveSettings'
import { OrgUnits } from './OrgUnits'
import { PaySettings } from './PaySettings'

export function SettingsPage() {
  const { t } = useI18n()
  const me = useSignedIn()
  return (
    <>
      <Heading title={t.settings} />
      <Password email={me.email} />
      <CompanySettings />
      {me.is_hr && <LeaveTypes />}
      {me.is_hr && <PaySettings />}
      <Holidays />
      <OrgUnits kind="departments" />
      <OrgUnits kind="positions" />
      {me.is_admin && <Accounts email={me.email} />}
    </>
  )
}

function Password({ email }: { email: string }) {
  const { t } = useI18n()
  const change = useChangePassword()
  const [done, setDone] = useState(0)
  const { fields, problem, submit } = useForm(change, (text) =>
    change.mutate(
      { current: text('current'), password: text('password') },
      {
        onSuccess: () => {
          toast(t.passwordChanged)
          setDone(done + 1)
        },
      },
    ),
  )
  return (
    <section className="card p-4 sm:p-6">
      <h2 className="font-semibold">{t.account}</h2>
      <p className="text-sm text-muted"><bdi dir="ltr">{email}</bdi></p>
      {/* A new key empties the fields after a change. */}
      <form key={done} onSubmit={submit} noValidate className="mt-4 grid items-start gap-4 sm:grid-cols-2">
        <div className="sm:col-span-2"><Alert>{problem}</Alert></div>
        <input type="email" name="username" autoComplete="username" value={email} readOnly hidden />
        <Field name="current" type="password" dir="ltr" autoComplete="current-password" label={t.currentPassword} error={fields.current} />
        <Field name="password" type="password" dir="ltr" autoComplete="new-password" label={t.newPassword} hint={t.passwordHint} error={fields.password} />
        <Button type="submit" className="justify-self-end sm:col-span-2" disabled={change.isPending}>{t.changePassword}</Button>
      </form>
    </section>
  )
}

function Accounts({ email }: { email: string }) {
  const { t } = useI18n()
  const accounts = usePages<Schemas['Account']>('/users')
  const [editing, setEditing] = useState<Schemas['Account']>()
  return (
    <section className="space-y-3">
      <div>
        <h2 className="font-semibold">{t.users}</h2>
        <p className="text-sm text-muted">{t.usersNote}</p>
      </div>
      <Loaded query={accounts}>
        {({ pages }) => (
          <ul className="card divide-y divide-line">
            {pages.flatMap((page) => page.items).map((account) => (
              <li key={account.id} className="flex flex-wrap items-center justify-between gap-2 p-4">
                <div className="min-w-0">
                  <p className="font-semibold">{account.name ?? <bdi dir="ltr">{account.email}</bdi>}</p>
                  {account.name && <p className="truncate text-sm text-muted"><bdi dir="ltr">{account.email}</bdi></p>}
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  {account.is_admin && <Badge>{t.admin}</Badge>}
                  {account.is_hr && <Badge>{t.hr}</Badge>}
                  {account.status !== 'active' && <Badge>{t.status[account.status]}</Badge>}
                  {account.email === email ? <span className="px-4 text-sm text-muted">{t.you}</span> : <Button look="ghost" onClick={() => setEditing(account)}>{t.edit}</Button>}
                </div>
              </li>
            ))}
          </ul>
        )}
      </Loaded>
      {accounts.hasNextPage && <Button onClick={() => void accounts.fetchNextPage()}>{t.more}</Button>}
      {editing && <AccessDialog account={editing} onClose={() => setEditing(undefined)} />}
    </section>
  )
}

function AccessDialog({ account, onClose }: { account: Schemas['Account']; onClose: () => void }) {
  const { t } = useI18n()
  const save = useSetAccess(account.id)
  const { problem, submit } = useForm(save, (_, data) =>
    save.mutate(
      { is_admin: data.has('is_admin'), is_hr: data.has('is_hr'), disabled: data.has('disabled') },
      {
        onSuccess: () => {
          toast(t.saved)
          onClose()
        },
      },
    ),
  )
  return (
    <Dialog title={account.name ?? account.email} onClose={onClose}>
      <form onSubmit={submit} className="space-y-2">
        <Alert>{problem}</Alert>
        <Check name="is_admin" label={t.isAdmin} defaultChecked={account.is_admin} />
        <Check name="is_hr" label={t.isHr} defaultChecked={account.is_hr} />
        <Check name="disabled" label={t.disabled} defaultChecked={account.status === 'disabled'} />
        <div className="flex justify-end gap-2 pt-2">
          <Button onClick={onClose}>{t.cancel}</Button>
          <Button type="submit" look="primary" disabled={save.isPending}>{t.save}</Button>
        </div>
      </form>
    </Dialog>
  )
}
