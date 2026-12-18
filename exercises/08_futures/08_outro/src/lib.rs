// This is our last exercise. Let's go down a more unstructured path!
// Try writing an **asynchronous REST API** to expose the functionality
// of the ticket management system we built throughout the course.
// It should expose endpoints to:
//  - Create a ticket
//  - Retrieve ticket details
//  - Patch a ticket
//
// Use Rust's package registry, crates.io, to find the dependencies you need
// (if any) to build this system.

// Solution: an `axum` router backed by an in-memory store shared behind an
// `Arc<RwLock<_>>` (see exercise 07_threads/13_without_channels).
//
//   POST  /tickets        {"title": "...", "description": "..."}  -> 201 + Ticket
//   GET   /tickets/{id}                                           -> 200 + Ticket | 404
//   PATCH /tickets/{id}   {"title"?, "description"?, "status"?}   -> 200 + Ticket | 404 | 400

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    ToDo,
    InProgress,
    Done,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ticket {
    pub id: u64,
    pub title: String,
    pub description: String,
    pub status: Status,
}

#[derive(Debug, Deserialize)]
pub struct TicketDraft {
    pub title: String,
    pub description: String,
}

#[derive(Debug, Deserialize)]
pub struct TicketPatch {
    pub title: Option<String>,
    pub description: Option<String>,
    pub status: Option<Status>,
}

#[derive(Default)]
pub struct TicketStore {
    tickets: BTreeMap<u64, Ticket>,
    counter: u64,
}

type SharedStore = Arc<RwLock<TicketStore>>;

fn validate(title: &str, description: &str) -> Result<(), (StatusCode, String)> {
    if title.is_empty() || title.len() > 50 {
        return Err((
            StatusCode::BAD_REQUEST,
            "The title must be between 1 and 50 bytes".into(),
        ));
    }
    if description.is_empty() || description.len() > 500 {
        return Err((
            StatusCode::BAD_REQUEST,
            "The description must be between 1 and 500 bytes".into(),
        ));
    }
    Ok(())
}

async fn create(
    State(store): State<SharedStore>,
    Json(draft): Json<TicketDraft>,
) -> Result<(StatusCode, Json<Ticket>), (StatusCode, String)> {
    validate(&draft.title, &draft.description)?;
    let mut store = store.write().unwrap();
    let id = store.counter;
    store.counter += 1;
    let ticket = Ticket {
        id,
        title: draft.title,
        description: draft.description,
        status: Status::ToDo,
    };
    store.tickets.insert(id, ticket.clone());
    Ok((StatusCode::CREATED, Json(ticket)))
}

async fn retrieve(
    State(store): State<SharedStore>,
    Path(id): Path<u64>,
) -> Result<Json<Ticket>, StatusCode> {
    let store = store.read().unwrap();
    store
        .tickets
        .get(&id)
        .cloned()
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

async fn patch(
    State(store): State<SharedStore>,
    Path(id): Path<u64>,
    Json(patch): Json<TicketPatch>,
) -> Result<Json<Ticket>, (StatusCode, String)> {
    let mut store = store.write().unwrap();
    let ticket = store
        .tickets
        .get_mut(&id)
        .ok_or((StatusCode::NOT_FOUND, "No such ticket".to_string()))?;

    let title = patch.title.as_deref().unwrap_or(&ticket.title);
    let description = patch.description.as_deref().unwrap_or(&ticket.description);
    validate(title, description)?;

    if let Some(title) = patch.title {
        ticket.title = title;
    }
    if let Some(description) = patch.description {
        ticket.description = description;
    }
    if let Some(status) = patch.status {
        ticket.status = status;
    }
    Ok(Json(ticket.clone()))
}

pub fn app() -> Router {
    let store: SharedStore = Arc::new(RwLock::new(TicketStore::default()));
    Router::new()
        .route("/tickets", post(create))
        .route("/tickets/{id}", get(retrieve).patch(patch))
        .with_state(store)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Method, Request};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    async fn call(
        app: &Router,
        method: Method,
        uri: &str,
        body: Option<serde_json::Value>,
    ) -> (StatusCode, Option<Ticket>) {
        let mut req = Request::builder().method(method).uri(uri);
        let body = match body {
            Some(b) => {
                req = req.header("content-type", "application/json");
                Body::from(b.to_string())
            }
            None => Body::empty(),
        };
        let response = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).ok())
    }

    #[tokio::test]
    async fn create_get_patch() {
        let app = app();

        let (status, ticket) = call(
            &app,
            Method::POST,
            "/tickets",
            Some(serde_json::json!({"title": "Rust", "description": "Learn it"})),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        let ticket = ticket.unwrap();
        assert_eq!(ticket.status, Status::ToDo);

        let (status, got) = call(&app, Method::GET, &format!("/tickets/{}", ticket.id), None).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(got.unwrap(), ticket);

        let (status, patched) = call(
            &app,
            Method::PATCH,
            &format!("/tickets/{}", ticket.id),
            Some(serde_json::json!({"status": "InProgress"})),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let patched = patched.unwrap();
        assert_eq!(patched.status, Status::InProgress);
        assert_eq!(patched.title, "Rust");
    }

    #[tokio::test]
    async fn not_found_and_validation() {
        let app = app();
        let (status, _) = call(&app, Method::GET, "/tickets/42", None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let (status, _) = call(
            &app,
            Method::POST,
            "/tickets",
            Some(serde_json::json!({"title": "", "description": "x"})),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
}
