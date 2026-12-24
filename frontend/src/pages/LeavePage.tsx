import { useState } from 'react'
import { useSignedIn } from '../api/auth'
import { useI18n } from '../i18n'
import { Button, ButtonLink, Empty, Heading, Icon } from '../ui'
import { Balances } from './employee/LeaveTab'
import { LeaveRequestDialog } from './LeaveRequestDialog'
import { Approvals, History } from './LeaveRequests'

/** What waits for me, what I have left and what I asked for. */
export function LeavePage() {
  const { t } = useI18n()
  const { employee_id, is_hr } = useSignedIn()
  const [asking, setAsking] = useState(false)
  return (
    <>
      <Heading title={t.leave} intro={t.leaveIntro}>
        <div className="flex flex-wrap gap-2">
          <ButtonLink to="/leave/calendar"><Icon name="calendar" />{t.teamCalendar}</ButtonLink>
          {(employee_id || is_hr) && <Button look="primary" onClick={() => setAsking(true)}><Icon name="plus" />{t.requestLeave}</Button>}
        </div>
      </Heading>
      <Approvals />
      {employee_id ? (
        <>
          <Balances employee={employee_id} />
          <History title={t.myRequests} />
        </>
      ) : (
        <Empty>{t.noRecord}</Empty>
      )}
      {asking && <LeaveRequestDialog onClose={() => setAsking(false)} />}
    </>
  )
}
