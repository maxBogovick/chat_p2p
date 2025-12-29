use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub sender_id: String,
    pub sender_name: String,
    pub content: String,
    pub timestamp: DateTime<Utc>,
    pub message_id: String,
}

impl ChatMessage {
    pub fn new(sender_id: String, sender_name: String, content: String) -> Self {
        Self {
            sender_id,
            sender_name,
            content,
            timestamp: Utc::now(),
            message_id: uuid::Uuid::new_v4().to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum NetworkMessage {
    Chat(ChatMessage),
    Join(String),
    Leave(String),
}
