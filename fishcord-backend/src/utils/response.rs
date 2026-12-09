use axum::{http::StatusCode, response::{IntoResponse, Response as AxumResponse}, Json};
use sea_orm::{DbErr};
use serde::Serialize;
use tokio::task::JoinError;
use std::collections::HashMap;

#[derive(Serialize)]
pub struct Response<T: Serialize = ()> {
    #[serde(skip)]
    pub status: StatusCode,
    pub has_errors: bool,
    pub errors: Vec<String>,
    pub form_errors: HashMap<String, Vec<String>>,
    pub data: Option<T>,
}

impl<T: Serialize> Response<T> {
    pub fn new(status: StatusCode) -> Self {
        Self { status: status, has_errors: false, errors: Vec::new(), form_errors: HashMap::new(), data: None }
    }

    pub fn ok(data: T) -> Self {
        Self { status: StatusCode::OK, has_errors: false, errors: Vec::new(), form_errors: HashMap::new(), data: Some(data) }
    }

    pub fn add_error(&mut self, reason: impl Into<String>) -> &mut Self {
        self.has_errors = true;
        self.errors.push(reason.into());
        self
    }

    pub fn add_form_error(&mut self, field: impl Into<String>, reason: impl Into<String>) -> &mut Self {
        self.has_errors = true;
        self.form_errors.entry(field.into()).or_default().push(reason.into());
        self
    }

    pub fn unauthorized_reason(reason: &str) -> Self {
        Self { status: StatusCode::UNAUTHORIZED, has_errors: true, errors: vec![reason.to_string()], form_errors: HashMap::new(), data: None }
    }

    pub fn unauthorized() -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            has_errors: true,
            errors: vec!["unauthorized".to_string()],
            form_errors: HashMap::new(),
            data: None,
        }
    }

    pub fn internalerr() -> Self {
        Self { status: StatusCode::INTERNAL_SERVER_ERROR, has_errors: true, errors: vec!["Internal Server Error".to_string()], form_errors: HashMap::new(), data: None }
    }

    pub fn notfound() -> Self {
        Self { status: StatusCode::NOT_FOUND, has_errors: true, errors: vec!["not found".to_string()], form_errors: HashMap::new(), data: None }
    }

    pub fn bad_form_field(field: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            has_errors: true,
            errors: Vec::new(),
            form_errors: HashMap::from([(field.into(), vec![reason.into()])]),
            data: None,
        }
    }

    pub fn forbidden() -> Self {
        Self {
            status: StatusCode::FORBIDDEN,
            has_errors: true,
            errors: vec!["Missing permissions".to_string()],
            form_errors: HashMap::new(), 
            data: None,
        }
    }

    pub fn bad_request(reason: &str) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            has_errors: true,
            errors: vec![reason.to_string()],
            form_errors: HashMap::new(),
            data: None,
        }
    }
}

impl<T: Serialize> Default for Response<T> {
    fn default() -> Self {
        Self {
            status: StatusCode::OK,
            has_errors: false,
            errors: Vec::new(),
            form_errors: HashMap::new(),
            data: None,
        }
    }
}

impl<T: Serialize> IntoResponse for Response<T> {
    fn into_response(mut self) -> AxumResponse {
        if self.has_errors && self.status == StatusCode::OK {
            self.status = StatusCode::IM_A_TEAPOT;
        }
        (self.status, Json(self)).into_response()
    }
}

impl<T: Serialize> From<DbErr> for Response<T> {
    fn from(e: DbErr) -> Self {
        tracing::error!("db error: {e:?}");
        Response::internalerr()
    }
}

impl<T: Serialize> From<JoinError> for Response<T> {
    fn from(e: JoinError) -> Self {
        tracing::error!("join error: {e:?}");
        Response::internalerr()
    }
}