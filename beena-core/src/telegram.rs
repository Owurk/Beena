use anyhow;
use tokio::fs;

const CONFIG_PATH: &str = "telegram.json";

pub async fn get_users() -> anyhow::Result<Option<Vec<i64>>> {
    let content = match fs::read_to_string(CONFIG_PATH).await {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(None);
        }
        Err(error) => return Err(error.into()),
    };

    let chat_ids: Vec<i64> = serde_json::from_str(&content)?;

    Ok(Some(chat_ids))
}
