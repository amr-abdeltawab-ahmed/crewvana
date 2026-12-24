import { useState, type ReactNode } from 'react'
import { useSignedIn } from '../api/auth'
import type { Schemas } from '../api/client'
import { named } from '../api/organisation'
import { percent, useComponents, useRules, useSaveComponent, useSaveRule } from '../api/payroll'
import { fill, fromMinor, toMinor, useI18n } from '../i18n'
import { Alert, Badge, Button, Check, Dialog, Empty, Field, Icon, Loaded, Select, toast, useForm } from '../ui'
import { Money } from './Payslips'

type PayComponent = Schemas['PayComponent']
type PayRule = Schemas['PayRule']

function List<T extends { id: string; name: string; name_ar?: string | null }>({ title, note, add, empty, query, about, dialog }: {
  title: string
  note?: string
  add: string
  empty: string
  query: { data?: T[]; error: Error | null; refetch: () => unknown }
  about: (item: T) => ReactNode
  dialog: (item: T | undefined, onClose: () => void) => ReactNode
}) {
  const { t, locale } = useI18n()
  const [editing, setEditing] = useState<T | 'new'>()
  return (
    <section className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="font-semibold">{title}</h2>
        <Button onClick={() => setEditing('new')}><Icon name="plus" />{add}</Button>
      </div>
      {note && <p className="text-sm text-muted">{note}</p>}
      <Loaded query={query}>
        {(list) =>
          list.length === 0 ? (
            <Empty>{empty}</Empty>
          ) : (
            <ul className="card divide-y divide-line">
              {list.map((item) => (
                <li key={item.id} className="flex items-center justify-between gap-2 p-4">
                  <div className="min-w-0 break-words">
                    <p className="font-semibold"><bdi>{named(locale, item.name, item.name_ar)}</bdi></p>
                    <div className="text-sm text-muted">{about(item)}</div>
                  </div>
                  <Button look="ghost" aria-label={`${t.edit}: ${named(locale, item.name, item.name_ar)}`} onClick={() => setEditing(item)}>{t.edit}</Button>
                </li>
              ))}
            </ul>
          )
        }
      </Loaded>
      {editing && dialog(editing === 'new' ? undefined : editing, () => setEditing(undefined))}
    </section>
  )
}

export function PaySettings() {
  const { t } = useI18n()
  const components = useComponents()
  const rules = useRules()
  return (
    <>
      <List<PayComponent>
        title={t.payComponents}
        add={t.addComponent}
        empty={t.noComponents}
        query={components}
        about={(c) => (
          <>
            {t.payKinds[c.kind]} · {c.amount_minor != null ? <Money minor={c.amount_minor} /> : fill(t.ofBase, { percent: `\u2066${percent(c.percent_bp ?? 0)}%\u2069` })}
          </>
        )}
        dialog={(item, onClose) => <ComponentDialog item={item} onClose={onClose} />}
      />
      <List<PayRule>
        title={t.payRules}
        note={t.payRulesNote}
        add={t.addRule}
        empty={t.noRules}
        query={rules}
        about={(rule) => (
          <>
            {rule.brackets.map((bracket) => (
              <p key={bracket.over_minor}>
                {t.above} <Money minor={bracket.over_minor} />: <bdi dir="ltr">{percent(bracket.rate_bp)}%</bdi>
              </p>
            ))}
            {rule.cap_minor != null && <p>{t.cap}: <Money minor={rule.cap_minor} /></p>}
            {!rule.enabled && <p className="mt-1"><Badge>{t.ruleOff}</Badge></p>}
          </>
        )}
        dialog={(item, onClose) => <RuleDialog item={item} onClose={onClose} />}
      />
    </>
  )
}

function Buttons({ busy, onClose }: { busy: boolean; onClose: () => void }) {
  const { t } = useI18n()
  return (
    <div className="flex justify-end gap-2">
      <Button onClick={onClose}>{t.cancel}</Button>
      <Button type="submit" look="primary" disabled={busy}>{t.save}</Button>
    </div>
  )
}

function ComponentDialog({ item, onClose }: { item?: PayComponent; onClose: () => void }) {
  const { t } = useI18n()
  const { currency, currency_decimals: decimals } = useSignedIn().company
  const save = useSaveComponent(item?.id)
  const [share, setShare] = useState(item?.percent_bp != null)
  const { fields, problem, submit } = useForm(save, (text) =>
    save.mutate(
      {
        name: text('name'),
        name_ar: text('name_ar') || null,
        kind: text('kind') as Schemas['PayKind'],
        // What cannot be read is -1, which the server refuses.
        amount_minor: share ? null : toMinor(text('value'), decimals),
        percent_bp: share ? toMinor(text('value'), 2) : null,
      },
      { onSuccess: () => { toast(t.saved); onClose() } },
    ),
  )
  const current = share
    ? item?.percent_bp != null ? percent(item.percent_bp) : ''
    : item?.amount_minor != null ? fromMinor(item.amount_minor, decimals) : ''
  return (
    <Dialog title={item ? t.editComponent : t.addComponent} onClose={onClose}>
      <form onSubmit={submit} noValidate className="space-y-4">
        <Alert>{problem}</Alert>
        <Field name="name" dir="auto" label={t.unitName} defaultValue={item?.name} error={fields.name} />
        <Field name="name_ar" lang="ar" dir="rtl" label={t.unitNameAr} hint={t.unitNameArHint} defaultValue={item?.name_ar ?? ''} error={fields.name_ar} />
        <Select name="kind" label={t.kind} defaultValue={item?.kind}>
          <option value="earning">{t.payKinds.earning}</option>
          <option value="deduction">{t.payKinds.deduction}</option>
        </Select>
        <Select label={t.calculatedAs} value={share ? 'percent' : 'amount'} onChange={(event) => setShare(event.target.value === 'percent')}>
          <option value="amount">{t.fixedAmount}</option>
          <option value="percent">{t.percentOfBase}</option>
        </Select>
        <Field key={String(share)} name="value" inputMode="decimal" dir="ltr" label={share ? t.percentLabel : `${t.amount} (${currency})`} defaultValue={current} error={fields.amount_minor ?? fields.percent_bp} />
        <Buttons busy={save.isPending} onClose={onClose} />
      </form>
    </Dialog>
  )
}

function RuleDialog({ item, onClose }: { item?: PayRule; onClose: () => void }) {
  const { t } = useI18n()
  const { currency, currency_decimals: decimals } = useSignedIn().company
  const save = useSaveRule(item?.id)
  const [brackets, setBrackets] = useState(() =>
    (item?.brackets ?? [{ over_minor: 0, rate_bp: 0 }]).map((b, key) => ({ key, over: fromMinor(b.over_minor, decimals), rate: percent(b.rate_bp) })),
  )
  const set = (key: number, change: { over?: string; rate?: string }) => setBrackets(brackets.map((b) => (b.key === key ? { ...b, ...change } : b)))
  const { fields, problem, submit } = useForm(save, (text, data) =>
    save.mutate(
      {
        name: text('name'),
        name_ar: text('name_ar') || null,
        cap_minor: text('cap').trim() ? toMinor(text('cap'), decimals) : null,
        brackets: brackets.map((b) => ({ over_minor: toMinor(b.over, decimals), rate_bp: toMinor(b.rate, 2) })),
        position: toMinor(text('position'), 0),
        enabled: data.has('enabled'),
      },
      { onSuccess: () => { toast(t.saved); onClose() } },
    ),
  )
  return (
    <Dialog title={item ? t.editRule : t.addRule} onClose={onClose}>
      <form onSubmit={submit} noValidate className="space-y-4">
        <Alert>{problem}</Alert>
        <Field name="name" dir="auto" label={t.unitName} defaultValue={item?.name} error={fields.name} />
        <Field name="name_ar" lang="ar" dir="rtl" label={t.unitNameAr} hint={t.unitNameArHint} defaultValue={item?.name_ar ?? ''} error={fields.name_ar} />
        <fieldset className="space-y-2">
          <legend className="text-sm font-semibold">{t.brackets}</legend>
          <p className="text-sm text-muted">{t.bracketsHint}</p>
          <Alert>{fields.brackets}</Alert>
          {brackets.map((b, i) => (
            <div key={b.key} className="flex flex-wrap items-end gap-2">
              <div className="min-w-0 flex-1">
                <Field inputMode="decimal" dir="ltr" label={`${t.above} (${currency})`} value={b.over} onChange={(event) => set(b.key, { over: event.target.value })} />
              </div>
              <div className="w-24">
                <Field inputMode="decimal" dir="ltr" label={t.percentLabel} value={b.rate} onChange={(event) => set(b.key, { rate: event.target.value })} />
              </div>
              {brackets.length > 1 && (
                <Button look="ghost" aria-label={`${t.delete}: ${t.bracket} ${i + 1}`} onClick={() => setBrackets(brackets.filter((other) => other.key !== b.key))}>{t.delete}</Button>
              )}
            </div>
          ))}
          {brackets.length < 20 && (
            <Button onClick={() => setBrackets([...brackets, { key: brackets[brackets.length - 1].key + 1, over: '', rate: '' }])}><Icon name="plus" />{t.addBracket}</Button>
          )}
        </fieldset>
        <Field name="cap" inputMode="decimal" dir="ltr" label={`${t.cap} (${currency})`} hint={t.capHint} defaultValue={item?.cap_minor != null ? fromMinor(item.cap_minor, decimals) : ''} error={fields.cap_minor} />
        <Field name="position" inputMode="numeric" dir="ltr" label={t.order} hint={t.orderHint} defaultValue={item?.position ?? 1} error={fields.position} />
        <Check name="enabled" label={t.ruleOn} defaultChecked={item?.enabled ?? true} />
        <Buttons busy={save.isPending} onClose={onClose} />
      </form>
    </Dialog>
  )
}
