use crate::message::ChatMessage;
use std::collections::{HashSet, VecDeque};

pub struct App {
    pub messages: VecDeque<ChatMessage>,
    pub input: String,
    pub username: String,
    pub peer_id: String,
    pub scroll_offset: usize,
    pub input_mode: InputMode,
    pub show_help: bool,
    pub connected_peers: HashSet<String>,
}

#[derive(PartialEq)]
pub enum InputMode {
    Normal,
    Editing,
}

impl App {
    pub fn new(username: String, peer_id: String) -> Self {
        Self {
            messages: VecDeque::new(),
            input: String::new(),
            username,
            peer_id,
            scroll_offset: 0,
            input_mode: InputMode::Editing,
            show_help: false,
            connected_peers: HashSet::new(),
        }
    }

    pub fn add_message(&mut self, message: ChatMessage) {
        self.messages.push_back(message);
        if self.messages.len() > 1000 {
            self.messages.pop_front();
        }
    }

    pub fn add_system_message(&mut self, content: String) {
        let message = ChatMessage::new(
            "SYSTEM".to_string(),
            "System".to_string(),
            content,
        );
        self.add_message(message);
    }

    pub fn add_peer(&mut self, peer_id: String) {
        if self.connected_peers.insert(peer_id.clone()) {
            self.add_system_message(format!("Peer connected: {}", &peer_id[..8]));
        }
    }

    pub fn remove_peer(&mut self, peer_id: &str) {
        if self.connected_peers.remove(peer_id) {
            self.add_system_message(format!("Peer disconnected: {}", &peer_id[..8]));
        }
    }

    pub fn clear_input(&mut self) {
        self.input.clear();
    }

    pub fn scroll_up(&mut self) {
        if self.scroll_offset > 0 {
            self.scroll_offset -= 1;
        }
    }

    pub fn scroll_down(&mut self) {
        if self.scroll_offset < self.messages.len().saturating_sub(1) {
            self.scroll_offset += 1;
        }
    }

    pub fn toggle_help(&mut self) {
        self.show_help = !self.show_help;
    }
}
