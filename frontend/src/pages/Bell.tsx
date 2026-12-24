import { useState } from 'react'
import { Link } from 'react-router'
import { useSignedIn } from '../api/auth'
import type { Schemas } from '../api/client'
import { useMarkRead, useNotifications } from '../api/events'
import { fill, formatDate, formatTime, useI18n } from '../i18n'
import { monthName } from './Payslips'
import { Alert, Button, Dialog, Icon, Loaded, useErrorText } from '../ui'

/** The bell in the header: how many are new, and a dialog with the latest. */
export function Bell() {
  const { t, locale } = useI18n()
  const { time_zone } = useSignedIn().company
  const notifications = useNotifications()
  const read = useMarkRead()
  const errorText = useErrorText()
  const [open, setOpen] = useState(false)
  const unread = notifications.data?.unread ?? 0

  const day = (date: string) => formatDate(date, locale, { day: 'numeric', month: 'short', year: 'numeric' })
  const text = ({ kind, name, email, start, end, month }: Schemas['Notification']) => {
    const when = !start ? '' : !end || start === end ? day(start) : `${day(start)} - ${day(end)}`
    // Isolated, so that a Latin name does not reorder an Arabic sentence.
    return fill(t.notes[kind] ?? kind, { name: `\u2068${name}\u2069`, email: `\u2068${email}\u2069`, when, month: month ? monthName(month, locale) : '' })
  }

  return (
    <>
      <Button look="ghost" className="max-md:min-w-11" aria-haspopup="dialog" aria-label={unread ? fill(t.unreadNotifications, { count: String(unread) }) : t.notifications} onClick={() => setOpen(true)}>
        <span className="relative">
          <Icon name="bell" />
          {unread > 0 && <span className="absolute -end-2 -top-2 min-w-4 rounded-full bg-alert px-1 text-center text-xs leading-4 text-surface">{unread > 99 ? '99+' : unread}</span>}
        </span>
        <span className="max-md:sr-only">{t.notifications}</span>
      </Button>
      {open && (
        <Dialog title={t.notifications} onClose={() => setOpen(false)}>
          <div className="space-y-3">
            <Alert>{errorText(read.error)}</Alert>
            <Loaded query={notifications}>
              {({ items }) => (
                <>
                  {items.length === 0 && <p className="text-muted">{t.noNotifications}</p>}
                  <ul className="divide-y divide-line">
                    {items.map((item) => (
                      <li key={item.id}>
                        <Link to={item.link} onClick={() => { if (!item.read) read.mutate({ id: item.id }); setOpen(false) }} className="flex gap-3 rounded-lg px-2 py-3 hover:bg-soft">
                          <span aria-hidden className={`mt-2 size-2 shrink-0 rounded-full ${item.read ? '' : 'bg-alert'}`} />
                          <span className="min-w-0 break-words">
                            <span className={`block ${item.read ? '' : 'font-semibold'}`}>
                              {!item.read && <span className="sr-only">{t.unread} </span>}{text(item)}
                            </span>
                            <time dateTime={item.at} className="block text-sm text-muted">{formatTime(item.at, locale, time_zone)}</time>
                          </span>
                        </Link>
                      </li>
                    ))}
                  </ul>
                </>
              )}
            </Loaded>
            <div className="flex flex-wrap justify-end gap-2">
              {unread > 0 && <Button disabled={read.isPending} onClick={() => read.mutate({ id: notifications.data!.items[0].id, and_older: true })}>{t.markAllRead}</Button>}
              {/* The dialog's own way of closing gives the focus back to the bell. */}
              <form method="dialog"><Button type="submit">{t.close}</Button></form>
            </div>
          </div>
        </Dialog>
      )}
    </>
  )
}
