import { useState } from 'react'
import { useSignedIn } from '../../api/auth'
import type { Schemas } from '../../api/client'
import { named } from '../../api/organisation'
import { useAddAdjustment, useAssign, useAssigned, useComponents, usePaged } from '../../api/payroll'
import { fill, toMinor, useI18n } from '../../i18n'
import { Alert, Badge, Button, Check, Dialog, Empty, Field, Icon, Loaded, Select, toast, useErrorText, useForm } from '../../ui'
import { Section } from '../EmployeePage'
import { DeleteDialog } from '../OrgUnits'
import { Money, monthName, PayslipList } from '../Payslips'

type Adjustment = Schemas['PayAdjustment']

/** For HR, under the contracts. */
export function PersonPay({ employee }: { employee: Schemas['Employee'] }) {
  const { t } = useI18n()
  // One's own pay is changed only when nobody else is HR: the same rule as for contracts.
  const edit = employee.can.edit_contracts
  return (
    <>
      <Components employee={employee.id} edit={edit} />
      <Adjustments employee={employee.id} edit={edit} />
      <h2 className="font-semibold">{t.payslips}</h2>
      <PayslipList key={employee.id} employee={employee.id} />
    </>
  )
}

function Components({ employee, edit }: { employee: string; edit: boolean }) {
  const { t, locale } = useI18n()
  const components = useComponents()
  const assigned = useAssigned(employee)
  const assign = useAssign(employee)
  const { fields, problem, submit } = useForm(assign, (_, data) =>
    assign.mutate({ component_ids: data.getAll('component').map(String) }, { onSuccess: () => toast(t.saved) }),
  )
  return (
    <Section title={t.payComponents}>
      <Loaded query={components}>
        {(all) => (
          <Loaded query={assigned}>
            {({ component_ids }) =>
              all.length === 0 ? (
                <p className="text-muted">{t.noComponents}</p>
              ) : (
                <form key={component_ids.join()} onSubmit={submit} className="space-y-2">
                  <Alert>{fields.component_ids ?? problem}</Alert>
                  <fieldset disabled={!edit} className="grid sm:grid-cols-2">
                    {all.map((c) => (
                      <Check key={c.id} name="component" value={c.id} defaultChecked={component_ids.includes(c.id)} label={`${named(locale, c.name, c.name_ar)} (${t.payKinds[c.kind]})`} />
                    ))}
                  </fieldset>
                  {edit && <div className="flex justify-end"><Button type="submit" disabled={assign.isPending}>{t.save}</Button></div>}
                </form>
              )
            }
          </Loaded>
        )}
      </Loaded>
    </Section>
  )
}

function Adjustments({ employee, edit }: { employee: string; edit: boolean }) {
  const { t, locale } = useI18n()
  const list = usePaged<Adjustment>('/pay-adjustments', employee)
  const errorText = useErrorText()
  const [adding, setAdding] = useState(false)
  const [deleting, setDeleting] = useState<Adjustment>()
  return (
    <section className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="font-semibold">{t.payAdjustments}</h2>
        {edit && <Button onClick={() => setAdding(true)}><Icon name="plus" />{t.addAdjustment}</Button>}
      </div>
      <Loaded query={list}>
        {({ pages }) => {
          const items = pages.flatMap((page) => page.items)
          if (!items.length) return <Empty>{t.noPayAdjustments}</Empty>
          return (
            <ul className="card divide-y divide-line">
              {items.map((item) => {
                const automatic = item.source === 'correction'
                // The stored reason of a correction is in English; it is worded here instead.
                const reason = automatic && item.for_period ? fill(t.correctionFor, { month: monthName(item.for_period.slice(0, 7), locale) }) : item.reason
                return (
                  <li key={item.id} className="flex flex-wrap items-center justify-between gap-2 p-4">
                    <div className="min-w-0 break-words">
                      <p className="font-semibold"><Money minor={item.amount_minor} /></p>
                      <p className="text-sm"><bdi>{reason}</bdi></p>
                      <p className="mt-1 flex flex-wrap gap-2">
                        {automatic && <Badge>{t.automatic}</Badge>}
                        <Badge>{item.run_id ? t.adjustmentPaid : t.adjustmentWaiting}</Badge>
                      </p>
                    </div>
                    {edit && !automatic && !item.run_id && <Button look="ghost" className="ms-auto" aria-label={`${t.delete}: ${reason}`} onClick={() => setDeleting(item)}>{t.delete}</Button>}
                  </li>
                )
              })}
            </ul>
          )
        }}
      </Loaded>
      <Alert>{list.data && errorText(list.error)}</Alert>
      {list.hasNextPage && <Button disabled={list.isFetchingNextPage} onClick={() => void list.fetchNextPage()}>{t.more}</Button>}
      {adding && <AddDialog employee={employee} onClose={() => setAdding(false)} />}
      {deleting && <DeleteDialog path={`/pay-adjustments/${deleting.id}`} name={deleting.reason} onClose={() => setDeleting(undefined)} />}
    </section>
  )
}

function AddDialog({ employee, onClose }: { employee: string; onClose: () => void }) {
  const { t } = useI18n()
  const { currency, currency_decimals: decimals } = useSignedIn().company
  const add = useAddAdjustment()
  const { fields, problem, submit } = useForm(add, (text) =>
    add.mutate(
      {
        employee_id: employee,
        // Zero is what the server refuses, also for what cannot be read.
        amount_minor: Math.max(toMinor(text('amount'), decimals), 0) * (text('direction') === 'remove' ? -1 : 1),
        reason: text('reason'),
      },
      { onSuccess: () => { toast(t.saved); onClose() } },
    ),
  )
  return (
    <Dialog title={t.addAdjustment} onClose={onClose}>
      <form onSubmit={submit} noValidate className="space-y-4">
        <Alert>{problem}</Alert>
        {/* Two choices rather than a minus sign, which phone number pads lack. */}
        <Select name="direction" label={t.change}>
          <option value="add">{t.addToPay}</option>
          <option value="remove">{t.takeFromPay}</option>
        </Select>
        <Field name="amount" inputMode="decimal" dir="ltr" label={`${t.amount} (${currency})`} error={fields.amount_minor} />
        <Field name="reason" dir="auto" maxLength={500} label={t.reason} hint={t.payReasonHint} error={fields.reason} />
        <div className="flex justify-end gap-2">
          <Button onClick={onClose}>{t.cancel}</Button>
          <Button type="submit" look="primary" disabled={add.isPending}>{t.save}</Button>
        </div>
      </form>
    </Dialog>
  )
}
