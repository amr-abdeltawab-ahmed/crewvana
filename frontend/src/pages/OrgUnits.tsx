import { useState } from 'react'
import { useSignedIn } from '../api/auth'
import type { Schemas } from '../api/client'
import { useRemove, useSaveUnit, useUnits, type Kind } from '../api/organisation'
import { fill, useI18n } from '../i18n'
import { Alert, Button, Dialog, Empty, Field, Icon, Loaded, toast, useForm } from '../ui'

type Unit = Schemas['OrgUnit']

/** Departments or positions: everyone reads them, HR changes them. */
export function OrgUnits({ kind }: { kind: Kind }) {
  const { t } = useI18n()
  const { is_hr } = useSignedIn()
  const units = useUnits(kind)
  const [editing, setEditing] = useState<Unit | 'new'>()
  const [deleting, setDeleting] = useState<Unit>()
  const words = kind === 'departments'
    ? { title: t.departments, add: t.addDepartment, edit: t.editDepartment, empty: t.noDepartments }
    : { title: t.positions, add: t.addPosition, edit: t.editPosition, empty: t.noPositions }
  return (
    <section className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="font-semibold">{words.title}</h2>
        {is_hr && <Button onClick={() => setEditing('new')}><Icon name="plus" />{words.add}</Button>}
      </div>
      <Loaded query={units}>
        {(list) =>
          list.length === 0 ? (
            <Empty>{words.empty}</Empty>
          ) : (
            <ul className="card divide-y divide-line">
              {list.map((unit) => (
                <li key={unit.id} className="flex flex-wrap items-center justify-between gap-2 p-4">
                  <div className="min-w-0 break-words">
                    <p className="font-semibold"><bdi>{unit.name}</bdi></p>
                    {unit.name_ar && <p className="text-sm text-muted"><bdi lang="ar">{unit.name_ar}</bdi></p>}
                  </div>
                  {is_hr && (
                    <div className="ms-auto flex gap-1">
                      <Button look="ghost" aria-label={`${t.edit}: ${unit.name}`} onClick={() => setEditing(unit)}>{t.edit}</Button>
                      <Button look="ghost" aria-label={`${t.delete}: ${unit.name}`} onClick={() => setDeleting(unit)}>{t.delete}</Button>
                    </div>
                  )}
                </li>
              ))}
            </ul>
          )
        }
      </Loaded>
      {editing && <UnitDialog kind={kind} title={editing === 'new' ? words.add : words.edit} unit={editing === 'new' ? undefined : editing} onClose={() => setEditing(undefined)} />}
      {deleting && <DeleteDialog path={`/${kind}/${deleting.id}`} name={deleting.name} onClose={() => setDeleting(undefined)} />}
    </section>
  )
}

function UnitDialog({ kind, title, unit, onClose }: { kind: Kind; title: string; unit?: Unit; onClose: () => void }) {
  const { t } = useI18n()
  const save = useSaveUnit(kind, unit?.id)
  const { fields, problem, submit } = useForm(save, (text) =>
    save.mutate(
      { name: text('name'), name_ar: text('name_ar') || null },
      {
        onSuccess: () => {
          toast(t.saved)
          onClose()
        },
      },
    ),
  )
  return (
    <Dialog title={title} onClose={onClose}>
      <form onSubmit={submit} noValidate className="space-y-4">
        <Alert>{problem}</Alert>
        <Field name="name" dir="auto" label={t.unitName} defaultValue={unit?.name} error={fields.name} />
        <Field name="name_ar" lang="ar" dir="rtl" label={t.unitNameAr} hint={t.unitNameArHint} defaultValue={unit?.name_ar ?? ''} error={fields.name_ar} />
        <div className="flex justify-end gap-2">
          <Button onClick={onClose}>{t.cancel}</Button>
          <Button type="submit" look="primary" disabled={save.isPending}>{t.save}</Button>
        </div>
      </form>
    </Dialog>
  )
}

/** Asks before deleting. A refusal, such as "in use", is shown here in the server's words. */
export function DeleteDialog({ path, name, note, onClose }: { path: string; name: string; note?: string; onClose: () => void }) {
  const { t } = useI18n()
  const remove = useRemove()
  const { problem, submit } = useForm(remove, () =>
    remove.mutate(path, {
      onSuccess: () => {
        toast(t.deleted)
        onClose()
      },
    }),
  )
  return (
    <Dialog title={t.delete} onClose={onClose}>
      <form onSubmit={submit} className="space-y-4">
        <Alert>{problem}</Alert>
        <p className="break-words">{fill(t.confirmDelete, { name: `\u2068${name}\u2069` })}</p>
        {note && <p className="text-sm text-muted">{note}</p>}
        <div className="flex justify-end gap-2">
          <Button onClick={onClose}>{t.cancel}</Button>
          <Button type="submit" look="primary" disabled={remove.isPending}>{t.delete}</Button>
        </div>
      </form>
    </Dialog>
  )
}
