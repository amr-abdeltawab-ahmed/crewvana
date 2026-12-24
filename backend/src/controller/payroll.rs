use axum::{
    extract::{Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};

use super::http::{Id, Json, Viewer, locale};
use crate::{
    App,
    model::{Page, payroll::*},
    service::{Result, payroll},
};

#[utoipa::path(get, path = "/api/pay-components", responses((status = 200, body = Vec<PayComponent>)))]
pub async fn list_pay_components(
    State(app): State<App>,
    Viewer(viewer): Viewer,
) -> Result<Json<Vec<PayComponent>>> {
    Ok(Json(payroll::components(&app.db, &viewer).await?))
}

#[utoipa::path(post, path = "/api/pay-components", request_body = PayComponentInput, responses((status = 201, body = PayComponent)))]
pub async fn create_pay_component(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Json(input): Json<PayComponentInput>,
) -> Result<(StatusCode, Json<PayComponent>)> {
    let saved = payroll::save_component(&app.db, &viewer, None, input).await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

#[utoipa::path(patch, path = "/api/pay-components/{id}", params(("id" = uuid::Uuid, Path)), request_body = PayComponentInput, responses((status = 200, body = PayComponent)))]
pub async fn update_pay_component(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Json(input): Json<PayComponentInput>,
) -> Result<Json<PayComponent>> {
    let saved = payroll::save_component(&app.db, &viewer, Some(id), input).await?;
    Ok(Json(saved))
}

#[utoipa::path(get, path = "/api/pay-rules", responses((status = 200, body = Vec<PayRule>)))]
pub async fn list_pay_rules(
    State(app): State<App>,
    Viewer(viewer): Viewer,
) -> Result<Json<Vec<PayRule>>> {
    Ok(Json(payroll::rules(&app.db, &viewer).await?))
}

#[utoipa::path(post, path = "/api/pay-rules", request_body = PayRuleInput, responses((status = 201, body = PayRule)))]
pub async fn create_pay_rule(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Json(input): Json<PayRuleInput>,
) -> Result<(StatusCode, Json<PayRule>)> {
    let saved = payroll::save_rule(&app.db, &viewer, None, input).await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

#[utoipa::path(patch, path = "/api/pay-rules/{id}", params(("id" = uuid::Uuid, Path)), request_body = PayRuleInput, responses((status = 200, body = PayRule)))]
pub async fn update_pay_rule(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Json(input): Json<PayRuleInput>,
) -> Result<Json<PayRule>> {
    let saved = payroll::save_rule(&app.db, &viewer, Some(id), input).await?;
    Ok(Json(saved))
}

#[utoipa::path(get, path = "/api/employees/{id}/components", params(("id" = uuid::Uuid, Path)), responses((status = 200, body = AssignedComponents)))]
pub async fn employee_components(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<Json<AssignedComponents>> {
    Ok(Json(payroll::assigned(&app.db, &viewer, id).await?))
}

#[utoipa::path(put, path = "/api/employees/{id}/components", params(("id" = uuid::Uuid, Path)), request_body = AssignedComponents, responses((status = 204)))]
pub async fn set_employee_components(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
    Json(input): Json<AssignedComponents>,
) -> Result<StatusCode> {
    payroll::assign(&app.db, &viewer, id, input).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/api/pay-adjustments", params(PayQuery), responses((status = 200, body = Page<PayAdjustment>)))]
pub async fn list_pay_adjustments(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Query(query): Query<PayQuery>,
) -> Result<Json<Page<PayAdjustment>>> {
    Ok(Json(payroll::adjustments(&app.db, &viewer, query).await?))
}

#[utoipa::path(post, path = "/api/pay-adjustments", request_body = PayAdjustmentInput, responses((status = 201, body = PayAdjustment)))]
pub async fn create_pay_adjustment(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Json(input): Json<PayAdjustmentInput>,
) -> Result<(StatusCode, Json<PayAdjustment>)> {
    let made = payroll::add_adjustment(&app.db, &viewer, input).await?;
    Ok((StatusCode::CREATED, Json(made)))
}

#[utoipa::path(delete, path = "/api/pay-adjustments/{id}", params(("id" = uuid::Uuid, Path)), responses((status = 204)))]
pub async fn delete_pay_adjustment(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<StatusCode> {
    payroll::delete_adjustment(&app.db, &viewer, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(get, path = "/api/payroll-runs", responses((status = 200, body = Vec<PayrollRun>)))]
pub async fn payroll_runs(
    State(app): State<App>,
    Viewer(viewer): Viewer,
) -> Result<Json<Vec<PayrollRun>>> {
    Ok(Json(payroll::runs(&app.db, &viewer).await?))
}

#[utoipa::path(post, path = "/api/payroll-runs", request_body = NewPayrollRun, responses((status = 201, body = PayrollRunDetail)))]
pub async fn create_payroll_run(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Json(input): Json<NewPayrollRun>,
) -> Result<(StatusCode, Json<PayrollRunDetail>)> {
    let made = payroll::create_run(&app.db, &viewer, input).await?;
    Ok((StatusCode::CREATED, Json(made)))
}

#[utoipa::path(get, path = "/api/payroll-runs/{id}", params(("id" = uuid::Uuid, Path)), responses((status = 200, body = PayrollRunDetail)))]
pub async fn payroll_run(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<Json<PayrollRunDetail>> {
    Ok(Json(payroll::run(&app.db, &viewer, id).await?))
}

#[utoipa::path(delete, path = "/api/payroll-runs/{id}", params(("id" = uuid::Uuid, Path)), responses((status = 204)))]
pub async fn delete_payroll_run(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<StatusCode> {
    payroll::delete_run(&app.db, &viewer, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(post, path = "/api/payroll-runs/{id}/recalculate", params(("id" = uuid::Uuid, Path)), responses((status = 200, body = PayrollRunDetail)))]
pub async fn recalculate_payroll_run(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<Json<PayrollRunDetail>> {
    Ok(Json(payroll::recalculate(&app.db, &viewer, id).await?))
}

#[utoipa::path(post, path = "/api/payroll-runs/{id}/finalize", params(("id" = uuid::Uuid, Path)), responses((status = 204)))]
pub async fn finalize_payroll_run(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<StatusCode> {
    payroll::finalize(&app, &viewer, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn attachment((name, content): (String, Vec<u8>), kind: &'static str) -> Response {
    let headers = [
        (
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        ),
        (header::CONTENT_TYPE, kind.to_owned()),
    ];
    (headers, content).into_response()
}

#[utoipa::path(get, path = "/api/payroll-runs/{id}/export.csv", params(("id" = uuid::Uuid, Path)), responses((status = 200, body = String, content_type = "text/csv")))]
pub async fn export_payroll_run(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<Response> {
    let file = payroll::export(&app.db, &viewer, id).await?;
    Ok(attachment(file, "text/csv; charset=utf-8"))
}

#[utoipa::path(get, path = "/api/payslips", params(PayQuery), responses((status = 200, body = Page<Payslip>)))]
pub async fn list_payslips(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Query(query): Query<PayQuery>,
) -> Result<Json<Page<Payslip>>> {
    Ok(Json(payroll::payslips(&app.db, &viewer, query).await?))
}

#[utoipa::path(get, path = "/api/payslips/{id}", params(("id" = uuid::Uuid, Path)), responses((status = 200, body = Payslip)))]
pub async fn payslip(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<Json<Payslip>> {
    Ok(Json(payroll::payslip(&app.db, &viewer, id).await?))
}

/// In the language of the request.
#[utoipa::path(get, path = "/api/payslips/{id}/pdf", params(("id" = uuid::Uuid, Path)), responses((status = 200, body = Vec<u8>, content_type = "application/pdf")))]
pub async fn payslip_pdf(
    State(app): State<App>,
    Viewer(viewer): Viewer,
    Id(id): Id,
) -> Result<Response> {
    let file = payroll::payslip_pdf(&app.db, &viewer, id, locale()).await?;
    Ok(attachment(file, "application/pdf"))
}
