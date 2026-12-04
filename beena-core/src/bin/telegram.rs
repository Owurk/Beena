use anyhow::Result;
use teloxide::dptree;
use teloxide::types::CallbackQuery;
use teloxide::types::{InlineKeyboardButton, InlineKeyboardMarkup};
use teloxide::{dispatching::UpdateFilterExt, prelude::*};
use tokio::fs;

const CONFIG_PATH: &str = "telegram.json";

async fn get_users() -> Result<Option<Vec<i64>>> {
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

async fn save_users(users: Vec<i64>) -> Result<()> {
    let json = serde_json::to_string_pretty(&users)?;

    fs::write(CONFIG_PATH, json).await?;

    Ok(())
}

async fn handle_message(bot: Bot, msg: Message) -> ResponseResult<()> {
    if msg.text() != Some("/start") {
        return Ok(());
    }

    match get_users().await {
        Ok(Some(existing_chat_ids)) => {
            let admin_chat_id = existing_chat_ids[0];
            if existing_chat_ids.contains(&msg.chat.id.0) {
                if msg.chat.id.0 == admin_chat_id {
                    bot.send_message(msg.chat.id, "You have already been registered as admin!")
                        .await?;
                } else {
                    bot.send_message(
                        msg.chat.id,
                        "You have already been registered as normal user!",
                    )
                    .await?;
                }
            } else {
                let requester_username = msg.chat.username();
                match requester_username {
                    Some(username) => {
                        let text = format!("User @{username} wants to connect to Beena.");
                        let requester_id = msg.chat.id.0;
                        let keyboard = InlineKeyboardMarkup::new([[
                            InlineKeyboardButton::callback(
                                "Confirm",
                                format!("confirm:{requester_id}"),
                            ),
                            InlineKeyboardButton::callback(
                                "Decline",
                                format!("decline:{requester_id}"),
                            ),
                        ]]);
                        bot.send_message(ChatId(admin_chat_id), text)
                            .reply_markup(keyboard)
                            .await?;
                        bot.send_message(
                            msg.chat.id,
                            "Request have been sent to the admin, wait for approval.",
                        )
                        .await?;
                    }
                    None => {
                        bot.send_message(
                            msg.chat.id,
                            "You have to set a username for your account first.",
                        )
                        .await?;
                    }
                }
            }
        }
        Ok(None) => {
            println!("Registered chat_id: {}", msg.chat.id);
            let users = vec![msg.chat.id.0];
            match save_users(users).await {
                Ok(()) => {
                    bot.send_message(
                        msg.chat.id,
                        "Beena notifications configured successfully!\nYou have been set as admin!",
                    )
                    .await?;
                }
                Err(e) => {
                    bot.send_message(
                        msg.chat.id,
                        format!(
                            "Failed to configure Beena notifications!\nError: {}",
                            e.to_string()
                        ),
                    )
                    .await?;
                }
            }
        }
        Err(error) => {
            println!("Failed to read configuration: {error:#}");

            bot.send_message(msg.chat.id, "Failed to read Telegram configuration.")
                .await?;

            return Ok(());
        }
    }

    Ok(())
}

async fn handle_callback(bot: Bot, q: CallbackQuery) -> ResponseResult<()> {
    // Acknowledge the press, otherwise the user's client shows a
    // loading spinner on the button for a few seconds.
    bot.answer_callback_query(q.id).await?;

    let Some(message) = q.message else {
        return Ok(());
    };
    let (chat_id, message_id) = (message.chat().id, message.id());

    let Some(data) = q.data else { return Ok(()) };
    let Some((action, requester)) = data.split_once(':') else {
        return Ok(());
    };
    let Ok(requester_chat_id) = requester.parse::<i64>() else {
        return Ok(());
    };

    if action == "confirm" {
        bot.send_message(ChatId(requester_chat_id), "Admin approved successfully!")
            .await?;
        let mut users = match get_users().await {
            Ok(users) => users.unwrap(),
            Err(e) => {
                bot.send_message(
                    ChatId(requester_chat_id),
                    format!("Failed to fetch users.\nError: {}", e.to_string()),
                )
                .await?;

                bot.edit_message_text(
                    chat_id,
                    message_id,
                    format!("Failed to fetch users.\nError: {}", e.to_string()),
                )
                .await?;

                return Ok(());
            }
        };

        // two fast presses run two concurrent handlers that both try to push to users
        if !users.contains(&requester_chat_id) {
            users.push(requester_chat_id);
        }
        match save_users(users).await {
            Ok(()) => {
                bot.send_message(
                    ChatId(requester_chat_id),
                    "You have been configured successfully.",
                )
                .await?;
            }
            Err(e) => {
                bot.send_message(
                    ChatId(requester_chat_id),
                    format!("Couldn't configure user.\nError: {}", e.to_string()),
                )
                .await?;
            }
        }

        bot.edit_message_text(chat_id, message_id, "Confirmed!")
            .await?;
    } else {
        bot.send_message(ChatId(requester_chat_id), "Approval denied by Admin.")
            .await?;

        bot.edit_message_text(chat_id, message_id, "Declined.")
            .await?;
    }

    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().expect("Failed to load .env file");

    let bot = Bot::from_env();

    //let handler = Update::filter_message().endpoint(handle_message);
    let handler = dptree::entry()
        .branch(Update::filter_message().endpoint(handle_message))
        .branch(Update::filter_callback_query().endpoint(handle_callback));

    println!("Telegram bot started");

    Dispatcher::builder(bot, handler)
        .enable_ctrlc_handler()
        .build()
        .dispatch()
        .await;

    Ok(())
}
