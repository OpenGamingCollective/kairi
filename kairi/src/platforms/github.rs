use anyhow::Result;
use kairi_config::GithubConfig;
use octocrab::Octocrab;

pub fn app(config: &GithubConfig) -> Result<Octocrab> {
    Ok(Octocrab::builder()
        .app_from_rsa_pem(config.app_id.into(), &config.pem)?
        .build()?)
}
