use anyhow::Result;
use beena_core::telegram::get_users;
use teloxide::dptree;
use teloxide::types::CallbackQuery;
use teloxide::types::{InlineKeyboardButton, InlineKeyboardMarkup};
use teloxide::{dispatching::UpdateFilterExt, prelude::*};
use tokio::fs;
const CONFIG_PATH: &str = "telegram.json";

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
                    bot.send_message(msg.chat.id, "You're already registered as the admin.")
                        .await?;
                } else {
                    bot.send_message(msg.chat.id, "You're already registered as a user.")
                        .await?;
                }
            } else {
                let requester_username = msg.chat.username();
                match requester_username {
                    Some(username) => {
                        let text = format!("@{username} would like to connect to Beena.");
                        let requester_id = msg.chat.id.0;
                        let keyboard = InlineKeyboardMarkup::new([[
                            InlineKeyboardButton::callback(
                                "Approve",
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
                            "Your request has been sent to the admin. You'll be notified once it's reviewed.",
                        )
                        .await?;
                    }
                    None => {
                        bot.send_message(
                            msg.chat.id,
                            "Please set a Telegram username first, then run /start again.",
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
                        "Beena is set up, and you've been registered as the admin.",
                    )
                    .await?;
                }
                Err(e) => {
                    bot.send_message(
                        msg.chat.id,
                        format!(
                            "Failed to set up Beena notifications.\nError: {}",
                            e.to_string()
                        ),
                    )
                    .await?;
                }
            }
        }
        Err(error) => {
            println!("Failed to read configuration: {error:#}");

            bot.send_message(
                msg.chat.id,
                "Something went wrong while reading the configuration. Please try again later.",
            )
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
        let mut users = match get_users().await {
            Ok(users) => users.unwrap(),
            Err(e) => {
                bot.send_message(
                    ChatId(requester_chat_id),
                    format!("Failed to load the user list.\nError: {}", e.to_string()),
                )
                .await?;

                bot.edit_message_text(
                    chat_id,
                    message_id,
                    format!("Failed to load the user list.\nError: {}", e.to_string()),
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
                    "The admin approved your request. You'll now receive Beena notifications.",
                )
                .await?;
            }
            Err(e) => {
                bot.send_message(
                    ChatId(requester_chat_id),
                    format!(
                        "Couldn't save the updated user list.\nError: {}",
                        e.to_string()
                    ),
                )
                .await?;
            }
        }

        bot.edit_message_text(chat_id, message_id, "Approved.")
            .await?;
    } else {
        bot.send_message(ChatId(requester_chat_id), "Your request has been declined.")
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
