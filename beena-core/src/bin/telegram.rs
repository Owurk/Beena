use anyhow::{Context, Result};
use beena_core::telegram::{User, get_users, save_users};
use teloxide::dptree;
use teloxide::types::{
    CallbackQuery, ChatId, InlineKeyboardButton, InlineKeyboardMarkup, MessageId,
};
use teloxide::{dispatching::UpdateFilterExt, prelude::*};

async fn handle_message(bot: Bot, msg: Message) -> ResponseResult<()> {
    // Own the text so the command's arguments don't borrow `msg`,
    // which is moved into the handlers below.
    let Some(text) = msg.text().map(str::to_owned) else {
        return Ok(());
    };

    let command: Vec<&str> = text.split_whitespace().collect();

    match command.as_slice() {
        ["/start"] => handle_start(bot, msg).await?,
        ["/users"] => handle_users(bot, msg).await?,
        ["/kick", target] => handle_kick(bot, msg, target).await?,
        ["/kick", ..] => {
            bot.send_message(msg.chat.id, "Usage: /kick <chat_id>")
                .await?;
        }
        _ => {}
    }

    Ok(())
}

async fn handle_start(bot: Bot, msg: Message) -> ResponseResult<()> {
    let users = match get_users().await {
        Ok(users) => users,
        Err(error) => {
            println!("Failed to read configuration: {error:#}");

            bot.send_message(
                msg.chat.id,
                "Something went wrong while reading the configuration. Please try again later.",
            )
            .await?;

            return Ok(());
        }
    };

    // A missing (or empty) configuration means the bot has not been set up
    // yet, so the first person to run /start becomes the admin.
    let Some(users) = users.filter(|users| !users.is_empty()) else {
        return register_admin(bot, msg).await;
    };

    let admin_chat_id = users[0].chat_id;

    if users.iter().any(|user| user.chat_id == msg.chat.id.0) {
        let reply = if msg.chat.id.0 == admin_chat_id {
            "You're already registered as the admin."
        } else {
            "You're already registered as a user."
        };

        bot.send_message(msg.chat.id, reply).await?;

        return Ok(());
    }

    let Some(username) = msg.chat.username() else {
        bot.send_message(
            msg.chat.id,
            "Please set a Telegram username first, then run /start again.",
        )
        .await?;

        return Ok(());
    };

    let text = format!("@{username} would like to connect to Beena.");
    let requester_id = msg.chat.id.0;
    let keyboard = InlineKeyboardMarkup::new([[
        InlineKeyboardButton::callback("Approve", format!("confirm:{requester_id}:{username}")),
        InlineKeyboardButton::callback("Decline", format!("decline:{requester_id}:{username}")),
    ]]);

    bot.send_message(ChatId(admin_chat_id), text)
        .reply_markup(keyboard)
        .await?;

    bot.send_message(
        msg.chat.id,
        "Your request has been sent to the admin. You'll be notified once it's reviewed.",
    )
    .await?;

    Ok(())
}

async fn register_admin(bot: Bot, msg: Message) -> ResponseResult<()> {
    println!("Registered chat_id: {}", msg.chat.id);

    if msg.chat.username().is_none() {
        bot.send_message(
            msg.chat.id,
            "Please set a Telegram username first, then run /start again.",
        )
        .await?;

        return Ok(());
    }

    match save_users(vec![User {
        chat_id: msg.chat.id.0,
        username: msg.chat.username().unwrap().to_owned(),
    }])
    .await
    {
        Ok(()) => {
            bot.send_message(
                msg.chat.id,
                "Beena is set up, and you've been registered as the admin.",
            )
            .await?;
        }
        Err(error) => {
            println!("Failed to save configuration: {error:#}");

            bot.send_message(
                msg.chat.id,
                format!("Failed to set up Beena notifications.\nError: {error}"),
            )
            .await?;
        }
    }

    Ok(())
}

async fn handle_users(bot: Bot, msg: Message) -> ResponseResult<()> {
    let users = match get_users().await {
        Ok(Some(users)) if !users.is_empty() => users,
        Ok(_) => {
            bot.send_message(
                msg.chat.id,
                "There are no registered users yet. Run /start to register as the admin.",
            )
            .await?;

            return Ok(());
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
    };

    // The first ID in the list belongs to the admin.
    if users[0].chat_id != msg.chat.id.0 {
        bot.send_message(msg.chat.id, "This command is only available to the admin.")
            .await?;

        return Ok(());
    }

    let list = users
        .iter()
        .enumerate()
        .map(|(index, user)| {
            if index == 0 {
                format!(
                    "{}. Username: {}, Chat ID: {} --- You (Admin)",
                    index + 1,
                    user.username,
                    user.chat_id
                )
            } else {
                format!(
                    "{}. Username: {}, Chat ID: {}",
                    index + 1,
                    user.username,
                    user.chat_id
                )
            }
        })
        .collect::<Vec<_>>()
        .join("\n");

    bot.send_message(msg.chat.id, format!("Registered users:\n{list}"))
        .await?;

    Ok(())
}

async fn handle_kick(bot: Bot, msg: Message, target: &str) -> ResponseResult<()> {
    let mut users = match get_users().await {
        Ok(Some(users)) if !users.is_empty() => users,
        Ok(_) => {
            bot.send_message(
                msg.chat.id,
                "There are no registered users yet. Run /start to register as the admin.",
            )
            .await?;

            return Ok(());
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
    };

    // The first ID in the list belongs to the admin.
    if users[0].chat_id != msg.chat.id.0 {
        bot.send_message(msg.chat.id, "This command is only available to the admin.")
            .await?;

        return Ok(());
    }

    let Ok(chat_id) = target.parse::<i64>() else {
        bot.send_message(
            msg.chat.id,
            format!("Invalid chat ID: {target}. Usage: /kick <chat_id>"),
        )
        .await?;

        return Ok(());
    };

    // Removing the first ID would leave the bot without an admin.
    if chat_id == msg.chat.id.0 {
        bot.send_message(msg.chat.id, "You can't kick yourself — you're the admin.")
            .await?;

        return Ok(());
    }

    let Some(index) = users.iter().position(|user| user.chat_id == chat_id) else {
        bot.send_message(
            msg.chat.id,
            format!("Chat ID {chat_id} is not a registered user. Use /users to see the list."),
        )
        .await?;

        return Ok(());
    };

    users.remove(index);

    if let Err(error) = save_users(users).await {
        println!("Failed to save configuration: {error:#}");

        bot.send_message(
            msg.chat.id,
            format!("Failed to update the user list.\nError: {error}"),
        )
        .await?;

        return Ok(());
    }

    bot.send_message(
        msg.chat.id,
        format!("User {chat_id} has been removed from Beena."),
    )
    .await?;

    // The removed user may have blocked the bot, so treat the notification
    // as best-effort.
    if let Err(error) = bot
        .send_message(
            ChatId(chat_id),
            "The admin has removed you from Beena. You'll no longer receive notifications.",
        )
        .await
    {
        println!("Failed to notify the removed user {chat_id}: {error}");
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

    let Some(data) = q.data else {
        return Ok(());
    };
    let Some((action, requester)) = data.split_once(':') else {
        return Ok(());
    };
    let Some((requester_chat_id, requester_username)) = requester.split_once(':') else {
        return Ok(());
    };
    let Ok(requester_chat_id) = requester_chat_id.parse::<i64>() else {
        return Ok(());
    };

    match action {
        "confirm" => {
            approve_request(
                &bot,
                chat_id,
                message_id,
                requester_chat_id,
                requester_username,
            )
            .await?
        }
        _ => decline_request(&bot, chat_id, message_id, requester_chat_id).await?,
    }

    Ok(())
}

async fn approve_request(
    bot: &Bot,
    chat_id: ChatId,
    message_id: MessageId,
    requester_chat_id: i64,
    requester_username: &str,
) -> ResponseResult<()> {
    let mut users = match get_users().await {
        Ok(Some(users)) if !users.is_empty() => users,
        Ok(_) => {
            bot.edit_message_text(
                chat_id,
                message_id,
                "Failed to approve: no registered users found.",
            )
            .await?;

            return Ok(());
        }
        Err(error) => {
            println!("Failed to read configuration: {error:#}");

            bot.edit_message_text(
                chat_id,
                message_id,
                "Failed to load the user list. Please try again later.",
            )
            .await?;

            return Ok(());
        }
    };

    // two fast presses run two concurrent handlers that both try to push to users
    if !users.iter().any(|user| user.chat_id == requester_chat_id) {
        users.push(User {
            chat_id: requester_chat_id,
            username: requester_username.to_owned(),
        });
    }

    if let Err(error) = save_users(users).await {
        println!("Failed to save configuration: {error:#}");

        bot.edit_message_text(
            chat_id,
            message_id,
            format!("Failed to save the updated user list.\nError: {error}"),
        )
        .await?;

        return Ok(());
    }

    bot.send_message(
        ChatId(requester_chat_id),
        "The admin approved your request. You'll now receive Beena notifications.",
    )
    .await?;

    bot.edit_message_text(chat_id, message_id, "Approved.")
        .await?;

    Ok(())
}

async fn decline_request(
    bot: &Bot,
    chat_id: ChatId,
    message_id: MessageId,
    requester_chat_id: i64,
) -> ResponseResult<()> {
    bot.send_message(ChatId(requester_chat_id), "Your request has been declined.")
        .await?;

    bot.edit_message_text(chat_id, message_id, "Declined.")
        .await?;

    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().context("Failed to load .env file")?;

    let bot = Bot::from_env();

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
