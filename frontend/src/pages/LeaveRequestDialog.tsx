import { useState, type FormEvent } from 'react'
import { useSignedIn } from '../api/auth'
import { ApiError } from '../api/client'
import { days, useLeaveTypes } from '../api/leave'
import { usePreview, useRequestLeave } from '../api/leaveRequests'
import { named, useChart } from '../api/organisation'
import { fill, useI18n } from '../i18n'
import { Alert, Button, Check, Dialog, Field, Loaded, Select, toast, useErrorText } from '../ui'

/** HR picks whom the request is for; "" is oneself, or nobody yet for HR without a record. */
function Person({ value, onChange }: { value: string; onChange: (id: string) => void }) {
  const { t } = useI18n()
  const { employee_id } = useSignedIn()
  const people = useChart()
  return (
    <Loaded query={people}>
      {(list) => (
        <Select label={t.forWhom} value={value} onChange={(event) => onChange(event.target.value)}>
          <option value="">{employee_id ? t.myself : t.choosePerson}</option>
          {list.filter((person) => person.id !== employee_id).map((person) => <option key={person.id} value={person.id}>{person.full_name}</option>)}
        </Select>
      )}
    </Loaded>
  )
}

export function LeaveRequestDialog({ onClose }: { onClose: () => void }) {
  const { t } = useI18n()
  const types = useLeaveTypes()
  return (
    <Dialog title={t.requestLeave} onClose={onClose}>
      <Loaded query={types}>
        {(list) => {
          const offered = list.filter((type) => !type.archived)
          if (offered.length) return <RequestForm types={offered} onClose={onClose} />
          return (
            <div className="space-y-4">
              <p className="text-muted">{t.noLeaveTypes}</p>
              <div className="flex justify-end"><Button onClick={onClose}>{t.close}</Button></div>
            </div>
          )
        }}
      </Loaded>
    </Dialog>
  )
}

function RequestForm({ types, onClose }: { types: { id: string; name: string; name_ar?: string | null }[]; onClose: () => void }) {
  const { t, locale } = useI18n()
  const { employee_id, is_hr } = useSignedIn()
  const [person, setPerson] = useState('')
  const [type, setType] = useState(types[0].id)
  const [start, setStart] = useState('')
  const [end, setEnd] = useState('')
  const [startsMidday, setStartsMidday] = useState(false)
  const [endsMidday, setEndsMidday] = useState(false)
  const [note, setNote] = useState('')
  const own = !person
  const nobody = own && !employee_id
  const input = { employee_id: person || undefined, leave_type_id: type, start_date: start, end_date: end, starts_midday: startsMidday, ends_midday: endsMidday }
  // A year still being typed is not asked about.
  const preview = usePreview(!nobody && start >= '1900' && end >= '1900' ? input : undefined)
  const create = useRequestLeave()
  const errorText = useErrorText()
  const error = create.error ?? preview.error
  const fields = error instanceof ApiError ? error.fields : {}
  const submit = (event: FormEvent) => {
    event.preventDefault()
    create.mutate(
      { ...input, private_note: (own && note.trim()) || null },
      {
        onSuccess: (made) => {
          toast(made.status === 'approved' ? t.leaveRecorded : t.requestSent)
          onClose()
        },
      },
    )
  }
  return (
    <form onSubmit={submit} onChange={() => { if (!create.isPending) create.reset() }} noValidate className="space-y-4">
      {is_hr && <Person value={person} onChange={setPerson} />}
      <Select label={t.leaveType} value={type} onChange={(event) => setType(event.target.value)} error={fields.leave_type_id}>
        {types.map((item) => <option key={item.id} value={item.id}>{named(locale, item.name, item.name_ar)}</option>)}
      </Select>
      <div>
        <Field type="date" label={t.start} value={start} onChange={(event) => { setStart(event.target.value); if (end === start) setEnd(event.target.value) }} error={fields.start_date} />
        <Check label={t.startsMidday} checked={startsMidday} onChange={(event) => setStartsMidday(event.target.checked)} />
      </div>
      <div>
        <Field type="date" label={t.end} value={end} min={start} onChange={(event) => setEnd(event.target.value)} error={fields.end_date} />
        <Check label={t.endsMidday} checked={endsMidday} onChange={(event) => setEndsMidday(event.target.checked)} />
      </div>
      {own && <Field dir="auto" maxLength={500} label={t.privateNoteField} hint={t.privateNoteHint} value={note} onChange={(event) => setNote(event.target.value)} error={fields.private_note} />}
      <p role="status" className="font-semibold">
        {preview.data ? fill(t.lengthDays, { days: days(preview.data.half_days) }) : preview.isFetching && t.counting}
      </p>
      <Alert>{errorText(error)}</Alert>
      <div className="flex justify-end gap-2">
        <Button onClick={onClose}>{t.cancel}</Button>
        <Button type="submit" look="primary" disabled={nobody || create.isPending || preview.isFetching}>{t.sendRequest}</Button>
      </div>
    </form>
  )
}
