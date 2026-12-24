import { useState } from 'react'
import { useSignedIn } from '../../api/auth'
import type { Schemas } from '../../api/client'
import { useDocuments, useUpload } from '../../api/organisation'
import { formatTime, tag, useI18n, type Locale } from '../../i18n'
import { Alert, Badge, Button, Check, Empty, Field, Loaded, Select, textLink, toast, useForm } from '../../ui'
import { Section } from '../EmployeePage'
import { DeleteDialog } from '../OrgUnits'

const categories = ['contract', 'identity', 'medical', 'other']
const types = ['application/pdf', 'image/png', 'image/jpeg']
const maxSize = 10 * 1024 * 1024

const size = (bytes: number, locale: Locale) =>
  new Intl.NumberFormat(tag(locale), { style: 'unit', unit: bytes < 1024 * 1024 ? 'kilobyte' : 'megabyte', maximumFractionDigits: 1 })
    .format(bytes < 1024 * 1024 ? Math.max(1, Math.round(bytes / 1024)) : bytes / 1024 / 1024)

/** Why the file is not worth sending. The server checks again, by the file's first bytes. */
function refusal(file: File) {
  if (!file.name) return 'chooseFile'
  if (file.size > maxSize) return 'fileTooLarge'
  if (!types.includes(file.type) && !/\.(pdf|png|jpe?g)$/i.test(file.name)) return 'fileType'
}

export function Documents({ employee }: { employee: Schemas['Employee'] }) {
  const { t, locale } = useI18n()
  const { company, is_hr, employee_id } = useSignedIn()
  const own = employee_id === employee.id
  const documents = useDocuments(employee.id)
  const [deleting, setDeleting] = useState<Schemas['EmployeeDocument']>()
  return (
    <>
      <Loaded query={documents}>
        {(list) =>
          list.length === 0 ? (
            <Empty>{t.noDocuments}</Empty>
          ) : (
            <ul className="card divide-y divide-line">
              {list.map((item) => (
                <li key={item.id} className="flex flex-wrap items-center justify-between gap-2 p-4">
                  <div className="min-w-0">
                    <p className="font-semibold break-all"><bdi>{item.name}</bdi></p>
                    <p className="text-sm text-muted">
                      {t.categories[item.category]} · {size(item.size, locale)} · {formatTime(item.created_at, locale, company.time_zone)}
                    </p>
                    {is_hr && !item.shared && item.category !== 'medical' && <p className="mt-2"><Badge>{t.notShared}</Badge></p>}
                  </div>
                  <div className="ms-auto flex flex-wrap items-center gap-2">
                    <a href={`/api/documents/${item.id}`} download aria-label={`${t.download}: ${item.name}`} className={`${textLink} inline-flex min-h-11 items-center px-2`}>{t.download}</a>
                    {is_hr && <Button look="ghost" aria-label={`${t.delete}: ${item.name}`} onClick={() => setDeleting(item)}>{t.delete}</Button>}
                  </div>
                </li>
              ))}
            </ul>
          )
        }
      </Loaded>
      <Upload employee={employee.id} own={own} />
      {deleting && <DeleteDialog path={`/documents/${deleting.id}`} name={deleting.name} onClose={() => setDeleting(undefined)} />}
    </>
  )
}

/** On the page rather than in a dialog, so that Escape cannot hide a file that is still going. */
function Upload({ employee, own }: { employee: string; own: boolean }) {
  const { t } = useI18n()
  const upload = useUpload(employee)
  const [refused, setRefused] = useState<ReturnType<typeof refusal>>()
  const [category, setCategory] = useState(categories[0])
  const [sent, setSent] = useState(0)
  const { fields, problem, submit } = useForm(upload, (text, data) => {
    const file = data.get('file') as File
    const why = refusal(file)
    setRefused(why)
    if (why) return
    upload.mutate(
      { file, category: text('category'), name: text('name').trim() || file.name, shared: data.has('shared') },
      {
        onSuccess: () => {
          toast(t.uploaded)
          setSent((n) => n + 1)
          setCategory(categories[0])
        },
      },
    )
  })
  return (
    <Section title={t.addDocument} note={own ? t.ownDocuments : undefined}>
      {/* A new key empties the fields after a file has arrived. */}
      <form key={sent} onSubmit={submit} noValidate aria-busy={upload.isPending} className="grid items-start gap-4 sm:grid-cols-2">
        <div className="sm:col-span-2"><Alert>{problem}</Alert></div>
        <Field
          name="file" type="file" accept=".pdf,.png,.jpg,.jpeg" label={t.file} hint={t.fileHint}
          onChange={(event) => {
            const file = event.target.files?.[0]
            setRefused(file && refusal(file))
            // The server's word was about the file before.
            if (upload.isError) upload.reset()
          }}
          error={refused ? t[refused] : fields.file}
        />
        <Select name="category" label={t.category} value={category} onChange={(event) => setCategory(event.target.value)} error={fields.category}>
          {categories.map((name) => <option key={name} value={name}>{t.categories[name]}</option>)}
        </Select>
        <Field name="name" dir="auto" label={t.documentName} hint={t.documentNameHint} error={fields.name} />
        {!own && (category === 'medical' ? <p className="text-sm text-muted">{t.medicalShared}</p> : <Check name="shared" label={t.share} />)}
        {upload.isPending && (
          <div role="status" className="sm:col-span-2">
            <p className="text-sm font-semibold">{t.uploading}</p>
            <progress aria-label={t.uploading} className="w-full accent-accent" />
          </div>
        )}
        <Button type="submit" look="primary" className="justify-self-end sm:col-span-2" disabled={upload.isPending}>{t.upload}</Button>
      </form>
    </Section>
  )
}
