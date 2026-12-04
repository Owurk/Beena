use anyhow::Context;
use tokio::fs;

const CONFIG_PATH: &str = "telegram.json";

/// Reads the registered Telegram chat IDs from `telegram.json`.
///
/// Returns `Ok(None)` when the file does not exist yet, meaning the bot has
/// not been set up and no admin is registered.
pub async fn get_users() -> anyhow::Result<Option<Vec<i64>>> {
    let content = match fs::read_to_string(CONFIG_PATH).await {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(None);
        }
        Err(error) => {
            return Err(error).context("failed to read `telegram.json`");
        }
    };

    let chat_ids: Vec<i64> =
        serde_json::from_str(&content).context("failed to parse `telegram.json`")?;

    Ok(Some(chat_ids))
}

/// Overwrites `telegram.json` with the given chat IDs.
pub async fn save_users(users: Vec<i64>) -> anyhow::Result<()> {
    let json = serde_json::to_string_pretty(&users).context("failed to serialize the user list")?;

    fs::write(CONFIG_PATH, json)
        .await
        .context("failed to write `telegram.json`")
}
