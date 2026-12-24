pub mod auth;
pub mod documents;
pub mod employees;
pub mod events;
pub mod http;
pub mod jobs;
pub mod leave;
pub mod leave_requests;
pub mod org;
pub mod payroll;

use utoipa::OpenApi;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::App;

#[derive(OpenApi)]
#[openapi(info(title = "Crewvana"), components(schemas(http::ErrorBody)))]
struct Document;

pub fn api() -> OpenApiRouter<App> {
    OpenApiRouter::with_openapi(Document::openapi())
        .routes(routes!(auth::setup_state, auth::setup))
        .routes(routes!(auth::login))
        .routes(routes!(auth::logout))
        .routes(routes!(auth::forgot))
        .routes(routes!(auth::password))
        .routes(routes!(auth::link, auth::use_link))
        .routes(routes!(auth::me, auth::update_me))
        .routes(routes!(auth::accounts))
        .routes(routes!(auth::set_access))
        .routes(routes!(employees::list, employees::create))
        .routes(routes!(employees::detail, employees::update))
        .routes(routes!(employees::private, employees::save_private))
        .routes(routes!(employees::contracts, employees::add_contract))
        .routes(routes!(employees::update_contract))
        .routes(routes!(employees::invite))
        .routes(routes!(employees::record_leaving, employees::undo_leaving))
        .routes(routes!(employees::erase))
        .routes(routes!(jobs::history, jobs::add))
        .routes(routes!(documents::list, documents::add))
        .routes(routes!(documents::download, documents::delete))
        .routes(routes!(org::departments, org::create_department))
        .routes(routes!(org::update_department, org::delete_department))
        .routes(routes!(org::positions, org::create_position))
        .routes(routes!(org::update_position, org::delete_position))
        .routes(routes!(org::chart))
        .routes(routes!(leave::leave_types, leave::create_leave_type))
        .routes(routes!(leave::update_leave_type))
        .routes(routes!(leave::holidays, leave::add_holiday))
        .routes(routes!(leave::delete_holiday))
        .routes(routes!(leave::update_company))
        .routes(routes!(leave::balances))
        .routes(routes!(leave::adjust_balance))
        .routes(routes!(
            payroll::list_pay_components,
            payroll::create_pay_component
        ))
        .routes(routes!(payroll::update_pay_component))
        .routes(routes!(payroll::list_pay_rules, payroll::create_pay_rule))
        .routes(routes!(payroll::update_pay_rule))
        .routes(routes!(
            payroll::employee_components,
            payroll::set_employee_components
        ))
        .routes(routes!(
            payroll::list_pay_adjustments,
            payroll::create_pay_adjustment
        ))
        .routes(routes!(payroll::delete_pay_adjustment))
        .routes(routes!(payroll::payroll_runs, payroll::create_payroll_run))
        .routes(routes!(payroll::payroll_run, payroll::delete_payroll_run))
        .routes(routes!(payroll::recalculate_payroll_run))
        .routes(routes!(payroll::finalize_payroll_run))
        .routes(routes!(payroll::export_payroll_run))
        .routes(routes!(payroll::list_payslips))
        .routes(routes!(payroll::payslip))
        .routes(routes!(payroll::payslip_pdf))
        .routes(routes!(leave_requests::preview_leave))
        .routes(routes!(
            leave_requests::leave_requests,
            leave_requests::create_leave_request
        ))
        .routes(routes!(leave_requests::leave_request))
        .routes(routes!(leave_requests::approve_leave))
        .routes(routes!(leave_requests::reject_leave))
        .routes(routes!(leave_requests::cancel_leave))
        .routes(routes!(leave_requests::leave_calendar))
        .routes(routes!(events::audit))
        .routes(routes!(events::notifications))
        .routes(routes!(events::read_notifications))
}
