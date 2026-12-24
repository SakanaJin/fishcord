//! Multipart helpers shared by every upload endpoint.
use axum::{extract::multipart::Field, http::StatusCode};

use crate::utils::Response;

/// Read a file field into memory, refusing as soon as it goes over `max_bytes`
/// (so a huge upload is cut off instead of being buffered first).
pub async fn read_file(mut field: Field<'_>, max_bytes: usize) -> Result<Vec<u8>, Response> {
    let mut out = Vec::new();
    while let Some(chunk) = field
        .chunk()
        .await
        .map_err(|e| {tracing::error!("file chunk error: {e:?}"); Response::bad_request("upload was interrupted")})?
    {
        if out.len() + chunk.len() > max_bytes {
            let mut r: Response = Response::new(StatusCode::PAYLOAD_TOO_LARGE);
            r.add_error(format!("file too large (max {} KB)", max_bytes / 1024));
            return Err(r);
        }
        out.extend_from_slice(&chunk);
    }
    if out.is_empty() {
        return Err(Response::bad_request("file is empty"));
    }
    Ok(out)
}

pub async fn read_text(field: Field<'_>) -> Result<String, Response> {
    field
        .text()
        .await
        .map_err(|_| Response::bad_request("invalid text field"))
}
