import { useState } from 'react'
import { useAction, useSignedIn } from '../../api/auth'
import { api, type Schemas } from '../../api/client'
import { useChart } from '../../api/organisation'
import { fill, formatDate, useI18n } from '../../i18n'
import { Alert, Badge, Button, Check, Dialog, Field, Select, toast, useForm } from '../../ui'

type Employee = Schemas['Employee']
type Open = 'record' | 'undo' | 'erase'

/** The last day, if one is recorded, and for HR what can be done about leaving. */
export function Leaving({ employee }: { employee: Employee }) {
  const { t, locale } = useI18n()
  const { company } = useSignedIn()
  const [open, setOpen] = useState<Open>()
  const last = employee.last_day
  // Dates are YYYY-MM-DD, so they compare as text.
  const left = !!last && last < company.today
  const button = (name: Open, label: string) => <Button onClick={() => setOpen(name)}>{label}</Button>
  const close = () => setOpen(undefined)
  return (
    <>
      {last && <Badge>{fill(left ? t.leftOn : t.lastDayOn, { date: formatDate(last, locale, { dateStyle: 'medium' }) })}</Badge>}
      {employee.erased && <Badge>{t.erased}</Badge>}
      {employee.can.offboard && (
        <>
          {button('record', last ? t.changeLastDay : t.recordLeaving)}
          {last && button('undo', t.undoLeaving)}
          {left && button('erase', t.erase)}
        </>
      )}
      {open === 'record' && <Record employee={employee} onClose={close} />}
      {open === 'undo' && <Undo employee={employee} onClose={close} />}
      {open === 'erase' && <Erase employee={employee} onClose={close} />}
    </>
  )
}

interface Props {
  employee: Employee
  onClose: () => void
}

function useLeaving(path: string, method: 'POST' | 'DELETE', onClose: () => void) {
  const { t } = useI18n()
  const action = useAction((input?: object) => api<void>(method, path, input))
  const done = () => {
    toast(t.saved)
    onClose()
  }
  return { ...action, send: (input?: object) => action.mutate(input, { onSuccess: done }) }
}

function Buttons({ label, disabled, onClose }: { label: string; disabled: boolean; onClose: () => void }) {
  const { t } = useI18n()
  return (
    <div className="flex justify-end gap-2">
      <Button onClick={onClose}>{t.cancel}</Button>
      <Button type="submit" look="primary" disabled={disabled}>{label}</Button>
    </div>
  )
}

function Record({ employee, onClose }: Props) {
  const { t } = useI18n()
  const { company } = useSignedIn()
  const people = useChart()
  const save = useLeaving(`/employees/${employee.id}/leaving`, 'POST', onClose)
  const { fields, problem, submit } = useForm(save, (text, data) =>
    save.send({ last_day: text('last_day'), manager_id: text('manager_id') || null, end_access: data.has('end_access') }),
  )
  return (
    <Dialog title={employee.last_day ? t.changeLastDay : t.recordLeaving} onClose={onClose}>
      <form onSubmit={submit} noValidate className="space-y-4">
        <p className="text-muted">{t.leavingNote}</p>
        <Alert>{problem}</Alert>
        <Field name="last_day" type="date" label={t.lastDay} defaultValue={employee.last_day ?? company.today} error={fields.last_day} />
        <Select name="manager_id" label={t.newManager} hint={t.newManagerHint} error={fields.manager_id}>
          <option value="">{t.none}</option>
          {people.data?.filter((p) => p.id !== employee.id).map((p) => <option key={p.id} value={p.id}>{p.full_name}</option>)}
        </Select>
        <Check name="end_access" label={t.endAccess} />
        <Buttons label={t.save} disabled={save.isPending} onClose={onClose} />
      </form>
    </Dialog>
  )
}

function Undo({ employee, onClose }: Props) {
  const { t } = useI18n()
  const save = useLeaving(`/employees/${employee.id}/leaving`, 'DELETE', onClose)
  const { problem, submit } = useForm(save, () => save.send())
  return (
    <Dialog title={t.undoLeaving} onClose={onClose}>
      <form onSubmit={submit} className="space-y-4">
        <p className="text-muted">{t.undoNote}</p>
        <Alert>{problem}</Alert>
        <Buttons label={t.undoLeaving} disabled={save.isPending} onClose={onClose} />
      </form>
    </Dialog>
  )
}

function Erase({ employee, onClose }: Props) {
  const { t } = useI18n()
  const [typed, setTyped] = useState('')
  const save = useLeaving(`/employees/${employee.id}/erase`, 'POST', onClose)
  const { fields, problem, submit } = useForm(save, () => save.send({ confirm: typed }))
  return (
    <Dialog title={t.erase} onClose={onClose}>
      <form onSubmit={submit} noValidate className="space-y-4">
        <p>{t.eraseNote}</p>
        <Alert>{problem}</Alert>
        <Field name="confirm" dir="auto" autoComplete="off" label={fill(t.eraseConfirm, { name: employee.full_name })} value={typed} onChange={(event) => setTyped(event.target.value)} error={fields.confirm} />
        <Buttons label={t.erase} disabled={save.isPending || typed.trim() !== employee.full_name} onClose={onClose} />
      </form>
    </Dialog>
  )
}
