use anyhow::Context;
use serde::{Deserialize, Serialize};
use tokio::fs;

const CONFIG_PATH: &str = "telegram.json";

#[derive(Serialize, Deserialize, Debug)]
pub struct User {
    pub chat_id: i64,
    pub username: String,
}

/// Reads the registered Telegram users from `telegram.json`.
///
/// Returns `Ok(None)` when the file does not exist yet, meaning the bot has
/// not been set up and no admin is registered.
pub async fn get_users() -> anyhow::Result<Option<Vec<User>>> {
    let content = match fs::read_to_string(CONFIG_PATH).await {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(None);
        }
        Err(error) => {
            return Err(error).context("failed to read `telegram.json`");
        }
    };

    let users: Vec<User> =
        serde_json::from_str(&content).context("failed to parse `telegram.json`")?;

    Ok(Some(users))
}

/// Overwrites `telegram.json` with the given registered users.
pub async fn save_users(users: Vec<User>) -> anyhow::Result<()> {
    let json = serde_json::to_string_pretty(&users).context("failed to serialize the user list")?;

    fs::write(CONFIG_PATH, json)
        .await
        .context("failed to write `telegram.json`")
}
