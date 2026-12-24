# Crewvana

**Open-source, self-hosted HR: people, leave and payroll, in English and Arabic.** For a small company that wants its staff records, time off and monthly pay on its own server.

> [!NOTE]
> Crewvana is **not legal or tax advice**. It ships no country's rules. Tax and insurance are rules that you set up yourself, and those in the demo data are invented examples.

![The home page: the week, and the leave that waits for a decision](.github/images/home.png)

[Features](#features) · [Quick start](#quick-start) · [Configuration](#configuration) · [How access works](#how-access-works) · [How payroll is calculated](#how-payroll-is-calculated) · [Tests](#tests) · [Limits](#limits)

## Features

- **People.** Employee records with contracts and salary, departments, positions, an org chart, job history, and documents (PDF, PNG or JPEG, up to 10 MB). National ids and bank accounts are encrypted in the database.
- **Leave.** Your own leave types, work week and public holidays. Whole and half days, balances that accrue monthly or are given at the start of the year, carry-over with a cap, approval by the manager or HR, and a team calendar.
- **Payroll.** Allowances, deductions, one-off adjustments and bracket rules with a cap. A month is a draft until HR finalizes it, and a finalized month never changes.
- **Payslips.** Employees read and download their own, as a PDF in English or Arabic. HR exports a month as CSV.
- **Leaving.** Record a last day, hand over the person's reports, and later erase their personal data.
- **Notifications and activity log.** In the app and, if set up, by email. Admin and HR see who did what, including who opened someone's salary or private data.
- **English and Arabic**, with right-to-left layout. It works on phones and in dark mode.

![The team calendar in Arabic, laid out right to left](.github/images/calendar.png)

![A payslip with its earnings and deductions](.github/images/payslip.png)

| A phone, in Arabic and dark mode |
|---|
| <img src=".github/images/phone-dark.png" alt="The leave page on a phone, in Arabic and dark mode" width="240"> |

## Quick start

You need [Docker](https://docs.docker.com/get-docker/) with Compose.

```sh
git clone https://github.com/amr-abdeltawab-ahmed/crewvana.git
cd crewvana
cp .env.example .env
for key in POSTGRES_PASSWORD ENCRYPTION_KEY; do echo "$key=$(openssl rand -hex 32)"; done >> .env
docker compose up -d --build --wait
```

The first build compiles the server and takes a few minutes. To try it with an invented company, run:

```sh
docker compose exec app /crewvana seed
```

Then open <http://localhost:8080> and sign in with one of these accounts. They share one password, which is printed **once**:

| Account | Who it is |
|---|---|
| `hr@example.com` | Admin and HR |
| `manager@example.com` | An engineering manager with a team |
| `employee@example.com` | An employee in that team |

The demo data has 18 people in four departments, leave around today's date, one person who has left, two finalized months of payroll and a draft of this month. It goes into an empty database only.

**Without demo data**, open <http://localhost:8080> and set up your company. The first account becomes admin and HR, so do this before anyone else can reach the server.

## Configuration

Settings are read from `.env`. After a change, run `docker compose up -d`.

| Variable | Default | Purpose |
|---|---|---|
| `POSTGRES_PASSWORD` | required | Password of the bundled database, fixed at its first start |
| `ENCRYPTION_KEY` | required | 64 hexadecimal digits that encrypt national ids and bank accounts |
| `APP_URL` | `http://localhost:8080` | Address where people open the app. Links in emails start with it, and cookies are marked secure when it starts with `https://` |
| `HTTP_PORT` | `8080` | Port on the host |
| `BIND_ADDRESS` | `127.0.0.1` | Set to `0.0.0.0` to accept other machines, behind a TLS proxy |
| `TRUST_PROXY` | `false` | `true` only behind your own proxy: sign-in limits then use the last address in `X-Forwarded-For` |
| `SMTP_URL` | empty | Mail server, such as `smtps://user:password@host:465`. Empty sends no email |
| `SMTP_FROM` | `hr@example.com` | Sender of the emails |
| `CARGO_BUILD_JOBS` | all cores | Lower it if the build runs out of memory |

If you change `HTTP_PORT`, change the port in `APP_URL` too.

**Keep a copy of `ENCRYPTION_KEY` apart from your database backups.** If it is lost, the national ids and bank accounts cannot be read again.

**Email.** Without a mail server, HR copies invitation links by hand, and "Forgot your password?" sends nothing. A locked-out person with an active account can get a one-hour reset link from the server:

```sh
docker compose exec app /crewvana reset-link person@example.com
```

To see the emails without sending them, set `SMTP_URL=smtp://mailpit:1025`, run `docker compose --profile mail up -d`, and read them at <http://localhost:8025>.

**Backup.** The database holds everything, including documents:

```sh
docker compose exec -T db pg_dump -U crewvana -Fc crewvana > backup.dump
```

## How access works

An account can be **admin**, **HR**, both or neither. A **manager** is anyone who has direct reports, and an **employee** sees their own record.

| Who | Can |
|---|---|
| Everyone | See the directory and org chart, and who of their department is on approved leave |
| Employee | See their own record, contracts, salary and payslips; edit their phone, address and emergency contact; upload documents; request and cancel leave |
| Manager | Also see the job history, leave balances and leave of direct reports, and decide their requests. Not their salary, private data or documents, and not the name of a leave type marked confidential |
| HR | Manage people, leave and payroll. Not approve their own leave (unless nobody else exists), and not change their own salary, pay or balance while someone else is in HR |
| Admin | Give and remove admin and HR rights, disable accounts, invite people, and read the activity log. Being admin alone shows no salary or private data |

- Nobody changes their own rights, and there is always at least one admin. An admin can give HR rights to another account; this is logged and all HR users are told.
- Without a mail server, whoever invites a person sees their invitation link and could use it, so give HR and admin rights only to people you trust.
- Every request is checked by the server. A private record that you may not see answers as if it did not exist.
- The approver is the nearest manager up the reporting line who is not away, or the direct manager, or HR. If there is no one else, an admin decides.
- Sign-in uses a session cookie that scripts cannot read, for 14 days. Passwords are hashed with Argon2, and sign-in is limited to 10 tries in 5 minutes for each IP address and each email.
- Anyone with access to the server or the database can read everything except the encrypted columns without the key.

## How payroll is calculated

Money is kept in whole minor units (such as cents), never as floating point. The currency and its decimals are chosen at setup.

1. The month's work days, holidays included, are its full pay. Someone who joins, leaves, takes unpaid leave or changes salary during the month is paid for their share, to the half day.
2. **Gross** is the basic pay, plus allowances (fixed amounts are prorated, percentages are of the basic pay), plus or minus adjustments.
3. **Deductions** are the pay rules, applied to gross with their brackets and cap, and the deductions assigned to the person.
4. **Net** is gross minus deductions. Each line is rounded once, half away from zero.

A month is refused if someone has no contract in it or would be paid less than zero. Finalizing calculates everything again and stops if anything changed since the draft. The database itself refuses changes to a finalized month.

A later change that reaches back into a finalized month (unpaid leave, a holiday, a salary, a hire date or a last day) adds a **correction** to the next run. Pay rules apply in the month where the correction lands.

## Tests

```sh
docker compose --profile test run --build --rm test
```

This runs the backend tests (money, permissions and races, on a real PostgreSQL). The web tests run with `npm ci && npm test` in `frontend/`, with [Node 26](https://nodejs.org/).

A browser test goes from an invitation to a downloaded payslip. It needs demo data with a password you choose, on a server without email, and it passes once for each seed because it finalizes the month. On an empty database:

```sh
export DEMO_PASSWORD="$(openssl rand -hex 16)"
docker compose exec -T -e DEMO_PASSWORD app /crewvana seed
docker compose run --rm --build e2e
```

The API is described at <http://localhost:8080/api/openapi.json>.

**Built with** Rust (axum, sqlx), PostgreSQL, React, TypeScript, Vite, Tailwind CSS and TanStack Query.

## Limits

- **Not legal or tax advice.** The rules are examples. Check the results against the law of your country before paying anyone.
- One company, one currency and one time zone for each installation. Crewvana does not send money to banks.
- Someone added after a month was finalized gets no automatic correction for that month: HR adds an adjustment.
- A last day recorded inside a finalized month makes a negative correction. The next run is then refused, naming the person, until HR adds an adjustment.
- Pay components and pay rules cannot be deleted. Rules can be switched off.
- Erasing a person's data keeps contracts, job history, leave dates and payslips. Payslips, the reasons of pay adjustments, and unsent emails to other people can still name them.
- Losing `ENCRYPTION_KEY` loses the national ids and bank accounts. There is no key rotation.
- If the server stops while it sends an email, that email can be sent twice.

## License

[MIT](LICENSE)
