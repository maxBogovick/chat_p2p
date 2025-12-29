mod app;
mod message;
mod network;
mod ui;

use anyhow::Result;
use app::{App, InputMode};
use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use message::ChatMessage;
use network::{P2PNetwork, PeerEvent};
use ratatui::{backend::CrosstermBackend, Terminal};
use std::io;
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::{info, error, debug, warn};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

#[tokio::main]
async fn main() -> Result<()> {
    // Создаем папку для логов
    std::fs::create_dir_all("log")?;

    // Настраиваем логирование в файл
    let file_appender = tracing_appender::rolling::never("log", "chat.log");
    let (non_blocking, _guard) = tracing_appender::non_blocking(file_appender);

    tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .with_writer(non_blocking)
                .with_ansi(false)
                .with_target(true)
                .with_line_number(true)
        )
        .with(tracing_subscriber::EnvFilter::from_default_env()
            .add_directive(tracing::Level::DEBUG.into()))
        .init();

    info!("=== P2P Chat Started ===");

    println!("Welcome to P2P Decentralized Chat!");
    println!("Logging to: log/chat.log");
    println!("Enter your username:");

    let mut username = String::new();
    io::stdin().read_line(&mut username)?;
    let username = username.trim().to_string();

    if username.is_empty() {
        println!("Username cannot be empty!");
        return Ok(());
    }

    info!("Username set to: {}", username);

    let local = tokio::task::LocalSet::new();

    local
        .run_until(async move {
            info!("Creating message channels");
            let (msg_tx, msg_rx) = mpsc::unbounded_channel::<ChatMessage>();
            let (cmd_tx, cmd_rx) = mpsc::unbounded_channel::<String>();
            let (peer_event_tx, peer_event_rx) = mpsc::unbounded_channel::<PeerEvent>();

            info!("Initializing P2P network...");
            let network = P2PNetwork::new(username.clone(), msg_tx, peer_event_tx).await?;
            let peer_id = network.peer_id_string();

            info!("Peer ID: {}", peer_id);
            println!("\nYour Peer ID: {}", peer_id);
            println!("Share this ID with others to connect!");
            println!("\nStarting chat interface...\n");

            tokio::time::sleep(Duration::from_secs(2)).await;

            info!("Spawning network task");
            tokio::task::spawn_local(network_task(network, cmd_rx));

            enable_raw_mode()?;
            let mut stdout = io::stdout();
            execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
            let backend = CrosstermBackend::new(stdout);
            let mut terminal = Terminal::new(backend)?;

            let mut app = App::new(username.clone(), peer_id.clone());
            app.add_system_message("Chat started. Searching for peers...".to_string());
            app.add_system_message("To connect manually, use /connect <multiaddr>".to_string());
            app.add_system_message(format!("Your address: /ip4/127.0.0.1/tcp/{}/p2p/{}",
                "...", peer_id));

            let result = run_app(&mut terminal, &mut app, msg_rx, cmd_tx, peer_event_rx).await;

            disable_raw_mode()?;
            execute!(
                terminal.backend_mut(),
                LeaveAlternateScreen,
                DisableMouseCapture
            )?;
            terminal.show_cursor()?;

            if let Err(err) = result {
                println!("Error: {:?}", err);
            }

            Ok::<(), anyhow::Error>(())
        })
        .await
}

async fn network_task(mut network: P2PNetwork, mut cmd_rx: mpsc::UnboundedReceiver<String>) {
    info!("Network task started");
    loop {
        tokio::select! {
            result = network.run() => {
                error!("Network task ended: {:?}", result);
                break;
            }
            Some(msg) = cmd_rx.recv() => {
                debug!("Network task received message to send: {}", msg);
                if let Err(e) = network.send_message(msg) {
                    error!("Failed to send message: {:?}", e);
                }
            }
        }
    }
    info!("Network task exiting");
}

async fn run_app<B: ratatui::backend::Backend>(
    terminal: &mut Terminal<B>,
    app: &mut App,
    mut msg_rx: mpsc::UnboundedReceiver<ChatMessage>,
    cmd_tx: mpsc::UnboundedSender<String>,
    mut peer_event_rx: mpsc::UnboundedReceiver<PeerEvent>,
) -> Result<()> {
    loop {
        terminal.draw(|f| ui::draw(f, app))?;

        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(50)) => {
                if event::poll(Duration::from_millis(0))? {
                    if let Event::Key(key) = event::read()? {
                        if key.kind == KeyEventKind::Press {
                            match app.input_mode {
                                InputMode::Normal => match key.code {
                                    KeyCode::Char('i') => {
                                        app.input_mode = InputMode::Editing;
                                    }
                                    KeyCode::Char('q') | KeyCode::Char('c') => {
                                        if key.modifiers.contains(event::KeyModifiers::CONTROL) {
                                            return Ok(());
                                        }
                                    }
                                    KeyCode::F(1) => {
                                        app.toggle_help();
                                    }
                                    _ => {}
                                },
                                InputMode::Editing => match key.code {
                                    KeyCode::Enter => {
                                        if !app.input.is_empty() {
                                            let message = ChatMessage::new(
                                                app.peer_id.clone(),
                                                app.username.clone(),
                                                app.input.clone(),
                                            );
                                            app.add_message(message.clone());
                                            let _ = cmd_tx.send(app.input.clone());
                                            app.clear_input();
                                        }
                                    }
                                    KeyCode::Char(c) => {
                                        if key.modifiers.contains(event::KeyModifiers::CONTROL) && c == 'c' {
                                            return Ok(());
                                        }
                                        app.input.push(c);
                                    }
                                    KeyCode::Backspace => {
                                        app.input.pop();
                                    }
                                    KeyCode::Esc => {
                                        app.input_mode = InputMode::Normal;
                                    }
                                    KeyCode::F(1) => {
                                        app.toggle_help();
                                    }
                                    _ => {}
                                },
                            }
                        }
                    }
                }
            }
            Some(message) = msg_rx.recv() => {
                app.add_message(message);
            }
            Some(peer_event) = peer_event_rx.recv() => {
                match peer_event {
                    PeerEvent::PeerConnected(peer_id) => {
                        app.add_peer(peer_id);
                    }
                    PeerEvent::PeerDisconnected(peer_id) => {
                        app.remove_peer(&peer_id);
                    }
                }
            }
        }
    }
}