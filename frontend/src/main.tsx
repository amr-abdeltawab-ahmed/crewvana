import '@fontsource/ibm-plex-sans-arabic/latin-400.css'
import '@fontsource/ibm-plex-sans-arabic/latin-600.css'
import '@fontsource/ibm-plex-sans-arabic/arabic-400.css'
import '@fontsource/ibm-plex-sans-arabic/arabic-600.css'
import { QueryCache, QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { BrowserRouter, Link, Navigate, Route, Routes } from 'react-router'
import { become, useMe, useSetupState } from './api/auth'
import { ApiError } from './api/client'
import './index.css'
import { useI18n } from './i18n'
import { ActivityPage } from './pages/ActivityPage'
import { Bell } from './pages/Bell'
import { ForgotPage, LinkPage, LoginPage, SetupPage } from './pages/AuthPage'
import { EmployeePage } from './pages/EmployeePage'
import { HomePage } from './pages/HomePage'
import { LeaveCalendarPage } from './pages/LeaveCalendarPage'
import { LeavePage } from './pages/LeavePage'
import { OrgPage } from './pages/OrgPage'
import { PayrollPage, RunPage } from './pages/Payroll'
import { PayslipsPage } from './pages/Payslips'
import { NewEmployeePage, PeoplePage } from './pages/PeoplePage'
import { SettingsPage } from './pages/SettingsPage'
import { Alert, Button, Shell, Skeleton, textLink, Toaster, useErrorText } from './ui'

function App() {
  const { t } = useI18n()
  const errorText = useErrorText()
  const me = useMe()
  const setup = useSetupState(me.data === null)
  const error = me.error ?? setup.error

  if (error) {
    return (
      <main className="mx-auto max-w-md space-y-3 p-6">
        <Alert>{errorText(error)}</Alert>
        <Button onClick={() => location.reload()}>{t.retry}</Button>
      </main>
    )
  }
  if (me.data === undefined || (me.data === null && !setup.data)) return <Skeleton />

  if (me.data === null) {
    const { needed, email } = setup.data!
    return (
      <Routes>
        {needed ? (
          <Route path="/setup" element={<SetupPage />} />
        ) : (
          <>
            <Route path="/login" element={<LoginPage email={email} />} />
            <Route path="/forgot" element={<ForgotPage />} />
            <Route path="/accept/:token" element={<LinkPage />} />
            <Route path="/reset/:token" element={<LinkPage />} />
          </>
        )}
        <Route path="*" element={<Navigate to={needed ? '/setup' : '/login'} replace />} />
      </Routes>
    )
  }
  return (
    <Routes>
      {/* A link opened while someone else is signed in still works: it signs in its own account. */}
      <Route path="/accept/:token" element={<LinkPage />} />
      <Route path="/reset/:token" element={<LinkPage />} />
      {['/login', '/setup', '/forgot'].map((path) => <Route key={path} path={path} element={<Navigate to="/" replace />} />)}
      <Route
        path="*"
        element={
          /* Another person starts with a fresh page, typed-in text included. */
          <Shell key={me.data.email} bell={<Bell />}>
            <Routes>
              <Route path="/" element={<HomePage me={me.data} />} />
              <Route path="/people" element={<PeoplePage />} />
              <Route path="/people/new" element={<NewEmployeePage />} />
              <Route path="/people/:id" element={<EmployeePage />} />
              <Route path="/org" element={<OrgPage />} />
              <Route path="/leave" element={<LeavePage />} />
              <Route path="/leave/calendar" element={<LeaveCalendarPage />} />
              <Route path="/activity" element={<ActivityPage />} />
              <Route path="/payroll" element={<PayrollPage />} />
              <Route path="/payroll/:id" element={<RunPage />} />
              <Route path="/payslips" element={<PayslipsPage />} />
              <Route path="/settings" element={<SettingsPage />} />
              <Route path="*" element={<p className="text-muted">{t.notFound} <Link to="/" className={textLink}>{t.home}</Link></p>} />
            </Routes>
          </Shell>
        }
      />
    </Routes>
  )
}

// A session that ended sends the person to sign in again.
const queryClient: QueryClient = new QueryClient({
  queryCache: new QueryCache({
    onError: (error) => {
      if (error instanceof ApiError && error.status === 401) become(queryClient, null)
    },
  }),
  defaultOptions: {
    // Repeating a request the server rejected does not help.
    queries: { retry: (count, error) => count < 2 && !(error instanceof ApiError && error.status < 500) },
  },
})

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <BrowserRouter>
        <App />
        <Toaster />
      </BrowserRouter>
    </QueryClientProvider>
  </StrictMode>,
)
