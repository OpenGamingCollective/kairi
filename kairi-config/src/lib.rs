use std::{fs, path::PathBuf};

use anyhow::{Context, Result, anyhow};
use serde::{Deserialize, Serialize};
use voting::Policy;

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct ConfigFile {
    pub discord: DiscordConfigFile,
    pub github: GithubConfigFile,
    #[serde(default)]
    pub typesafe: TypesafeConfigFile,
    #[serde(default)]
    pub voting: VotingConfig,
    #[serde(default)]
    pub public_inbox: PublicInboxConfig,
    #[serde(default)]
    pub github_trigger: GithubTriggerConfig,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct PublicInboxConfig {
    pub url: String,
}

impl Default for PublicInboxConfig {
    fn default() -> Self {
        Self {
            url: "https://lists.opengamingcollective.org".to_string(),
        }
    }
}

#[derive(Debug, Default, Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct VotingConfig {
    /// Infra inventory members JSON
    pub members_path: Option<PathBuf>,
    /// Infra inventory groups JSON
    pub groups_path: Option<PathBuf>,
    #[serde(flatten)]
    pub policy: Policy,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone)]
/// TypeSafe account config used for Jev
pub struct TypesafeConfigFile {
    pub token: String,
    pub token_path: PathBuf,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone)]
pub struct DiscordConfigFile {
    pub token: String,
    pub token_path: PathBuf,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone)]
pub struct GithubConfigFile {
    pub app_id: u64,
    pub pem_path: PathBuf,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone)]
#[serde(default)]
pub struct GithubTriggerConfig {
    pub listen: String,
    pub triggers: Vec<Trigger>,
}

/// `sources` are `workflow_ref`s, e.g. `owner/repo/.github/workflows/notify.yml@refs/heads/main`
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct Trigger {
    pub sources: Vec<String>,
    pub repository: String,
    pub workflow: String,
    pub branch: String,
}

impl ConfigFile {
    pub fn build(file_content: &str) -> Result<Self> {
        toml::from_str(file_content).context("Failed to parse config")
    }
}

/*
    Config is the struct exposed to the callers
*/
#[derive(Debug, Deserialize, Serialize, Clone, Default)]
pub struct Config {
    pub discord: DiscordConfig,
    pub github: GithubConfig,
    #[serde(default)]
    pub typesafe: TypesafeConfig,
    #[serde(default)]
    pub voting: VotingConfig,
    #[serde(default)]
    pub public_inbox: PublicInboxConfig,
    #[serde(default)]
    pub github_trigger: GithubTriggerConfig,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone)]
/// TypeSafe account config used for Jev
pub struct TypesafeConfig {
    pub token: String,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone)]
pub struct DiscordConfig {
    pub token: String,
}

#[derive(Debug, Default, Deserialize, Serialize, Clone)]
pub struct GithubConfig {
    pub app_id: u64,
    pub pem: String,
}

impl Config {
    pub fn build(file_content: &str) -> Result<Self> {
        let config_file = ConfigFile::build(file_content)?;

        // Read directly from the path if any
        let discord_token = match config_file.discord.token_path.is_empty() {
            true => config_file.discord.token,
            false => fs::read_to_string(config_file.discord.token_path)?,
        }
        .trim()
        .to_string();

        // Read directly from the path if any
        let typesafe_token = match config_file.typesafe.token_path.is_empty() {
            true => config_file.typesafe.token,
            false => fs::read_to_string(config_file.typesafe.token_path)?,
        }
        .trim()
        .to_string();

        // Read directly from the path if any
        let github_pem = match config_file.github.pem_path.is_empty() {
            true => "".to_string(),
            false => fs::read_to_string(config_file.github.pem_path)?,
        }
        .trim()
        .to_string();

        let mut voting = config_file.voting;
        // `members_path = ""` leaves it unset
        voting.members_path = voting.members_path.filter(|path| !path.is_empty());
        voting.groups_path = voting.groups_path.filter(|path| !path.is_empty());
        voting
            .policy
            .check()
            .map_err(|error| anyhow!("voting.{error}"))?;

        Ok(Self {
            discord: DiscordConfig {
                token: discord_token,
            },
            github: GithubConfig {
                app_id: config_file.github.app_id,
                pem: github_pem,
            },
            typesafe: TypesafeConfig {
                token: typesafe_token,
            },
            voting,
            public_inbox: config_file.public_inbox,
            github_trigger: config_file.github_trigger,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str =
        "[discord]\ntoken = \"t\"\ntoken_path = \"\"\n[github]\napp_id = 0\npem_path = \"\"\n";

    #[test]
    fn voting_defaults_to_half_quorums_without_a_roster() {
        let voting = Config::build(MINIMAL).unwrap().voting;
        assert_eq!(voting.members_path, None);
        assert_eq!(voting.groups_path, None);
        assert_eq!(voting.policy.internal_quorum, 0.5);
        assert_eq!(voting.policy.coalition_quorum, 0.5);
        assert_eq!(voting.policy.window_hours, 24);
    }

    #[test]
    fn voting_settings_are_read() {
        let config = format!(
            "{MINIMAL}[voting]\nmembers_path = \"/run/members.json\"\ngroups_path = \"/run/groups.json\"\ninternal_quorum = 0.25\n"
        );
        let voting = Config::build(&config).unwrap().voting;
        assert_eq!(
            voting.members_path,
            Some(PathBuf::from("/run/members.json"))
        );
        assert_eq!(voting.groups_path, Some(PathBuf::from("/run/groups.json")));
        assert_eq!(voting.policy.internal_quorum, 0.25);
        assert_eq!(voting.policy.coalition_quorum, 0.5);
    }

    #[test]
    fn github_trigger_is_off_by_default() {
        let github_trigger = Config::build(MINIMAL).unwrap().github_trigger;
        assert!(github_trigger.listen.is_empty());
        assert!(github_trigger.triggers.is_empty());
    }

    #[test]
    fn github_triggers_are_read() {
        let config = format!(
            "{MINIMAL}[github_trigger]\nlisten = \"127.0.0.1:8090\"\n[[github_trigger.triggers]]\nsources = [\"o/a/.github/workflows/n.yml@refs/heads/main\"]\nrepository = \"o/web\"\nworkflow = \"deploy.yml\"\nbranch = \"main\"\n"
        );
        let github_trigger = Config::build(&config).unwrap().github_trigger;
        assert_eq!(github_trigger.listen, "127.0.0.1:8090");
        assert_eq!(
            github_trigger.triggers[0].sources,
            ["o/a/.github/workflows/n.yml@refs/heads/main"]
        );
        assert_eq!(github_trigger.triggers[0].workflow, "deploy.yml");
    }

    #[test]
    fn quorums_are_shares() {
        let config = format!("{MINIMAL}[voting]\ncoalition_quorum = 50\n");
        assert!(Config::build(&config).is_err());
        let config = format!("{MINIMAL}[voting]\nwindow_hours = 0\n");
        assert!(Config::build(&config).is_err());
    }

    #[test]
    fn example_config_is_valid() {
        let config = Config::build(include_str!("../../config.example.toml")).unwrap();
        assert_eq!(config.github_trigger.triggers[0].workflow, "deploy.yml");
    }
}
