use std::sync::Arc;

use anyhow::{Context, Result};
use axum::{
    Router,
    extract::State,
    http::{HeaderMap, StatusCode, header::AUTHORIZATION},
    response::{IntoResponse, Response},
    routing::post,
};
use kairi_config::{GithubTriggerConfig, Trigger};
use kameo::prelude::*;
use octocrab::{
    Octocrab,
    jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet},
};
use reqwest::Client;
use serde::Deserialize;
use tokio::{net::TcpListener, task::JoinHandle};
use tracing::{info, warn};

use crate::USER_AGENT;

const ISSUER: &str = "https://token.actions.githubusercontent.com";
const AUDIENCE: &str = "kairi";

#[derive(Clone)]
pub struct GithubTriggerArgs {
    pub config: GithubTriggerConfig,
    pub github: Octocrab,
}

pub struct GithubTrigger {
    server: JoinHandle<()>,
}

struct Endpoint {
    github: Octocrab,
    client: Client,
    triggers: Vec<Trigger>,
}

#[derive(Deserialize)]
struct Claims {
    workflow_ref: String,
}

impl Actor for GithubTrigger {
    type Args = GithubTriggerArgs;
    type Error = anyhow::Error;

    fn name() -> &'static str {
        "github-trigger"
    }

    async fn on_start(args: Self::Args, _actor_ref: ActorRef<Self>) -> Result<Self, Self::Error> {
        let listener = TcpListener::bind(&args.config.listen).await?;
        let endpoint = Endpoint {
            github: args.github,
            client: Client::builder().user_agent(USER_AGENT).build()?,
            triggers: args.config.triggers,
        };
        let router = Router::new()
            .route("/trigger", post(handle))
            .with_state(Arc::new(endpoint));
        let server = tokio::spawn(async move {
            if let Err(error) = axum::serve(listener, router).await {
                warn!(%error, "github-trigger endpoint stopped");
            }
        });
        Ok(Self { server })
    }

    async fn on_stop(
        &mut self,
        _actor_ref: WeakActorRef<Self>,
        _reason: ActorStopReason,
    ) -> Result<(), Self::Error> {
        self.server.abort();
        Ok(())
    }
}

async fn handle(State(endpoint): State<Arc<Endpoint>>, headers: HeaderMap) -> Response {
    let Some(token) = headers
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(claims) = endpoint.verify(token).await else {
        return StatusCode::UNAUTHORIZED.into_response();
    };

    let mut status = StatusCode::FORBIDDEN;
    for trigger in &endpoint.triggers {
        if !trigger.sources.contains(&claims.workflow_ref) {
            continue;
        }
        match endpoint.dispatch(trigger).await {
            Ok(()) => {
                info!(source = %claims.workflow_ref, workflow = %trigger.workflow, "workflow dispatched");
                status = StatusCode::NO_CONTENT;
            }
            Err(error) => {
                warn!(%error, workflow = %trigger.workflow, "workflow dispatch failed");
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "workflow dispatch failed",
                )
                    .into_response();
            }
        }
    }
    status.into_response()
}

impl Endpoint {
    async fn verify(&self, token: &str) -> Result<Claims> {
        let kid = decode_header(token)?.kid.context("token has no key id")?;
        let keys: JwkSet = self
            .client
            .get(format!("{ISSUER}/.well-known/jwks"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let jwk = keys.find(&kid).context("unknown key id")?;

        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_audience(&[AUDIENCE]);
        validation.set_issuer(&[ISSUER]);
        Ok(decode::<Claims>(token, &DecodingKey::from_jwk(jwk)?, &validation)?.claims)
    }

    async fn dispatch(&self, trigger: &Trigger) -> Result<()> {
        let (owner, repo) = trigger
            .repository
            .split_once('/')
            .context("repository isn't owner/repo")?;
        let installation = self
            .github
            .apps()
            .get_repository_installation(owner, repo)
            .await?;
        self.github
            .installation(installation.id)?
            .actions()
            .create_workflow_dispatch(owner, repo, &trigger.workflow, &trigger.branch)
            .send()
            .await?;
        Ok(())
    }
}
