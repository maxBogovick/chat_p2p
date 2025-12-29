use crate::app::{App, InputMode};
use ratatui::{
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, Paragraph, Wrap},
    Frame,
};

pub fn draw(f: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(1),
            Constraint::Length(3),
            Constraint::Length(1),
        ])
        .split(f.area());

    draw_header(f, app, chunks[0]);
    draw_messages(f, app, chunks[1]);
    draw_input(f, app, chunks[2]);
    draw_status(f, app, chunks[3]);

    if app.show_help {
        draw_help(f);
    }
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let peers_count = app.connected_peers.len();
    let peers_text = if peers_count == 0 {
        "No peers connected".to_string()
    } else if peers_count == 1 {
        "1 peer connected".to_string()
    } else {
        format!("{} peers connected", peers_count)
    };

    let header = Paragraph::new(vec![Line::from(vec![
        Span::styled("P2P Chat", Style::default().fg(Color::Cyan).bold()),
        Span::raw(" | "),
        Span::styled(&app.username, Style::default().fg(Color::Green)),
        Span::raw(" | "),
        Span::styled(
            peers_text,
            Style::default().fg(if peers_count > 0 {
                Color::Green
            } else {
                Color::Yellow
            }),
        ),
    ])])
    .block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Cyan))
            .title(" Decentralized Chat ")
            .title_alignment(Alignment::Center),
    )
    .alignment(Alignment::Center);

    f.render_widget(header, area);
}

fn draw_messages(f: &mut Frame, app: &App, area: Rect) {
    let messages: Vec<ListItem> = app
        .messages
        .iter()
        .rev()
        .map(|m| {
            let time = m.timestamp.format("%H:%M:%S");

            let content = if m.sender_name == "System" {
                Line::from(vec![
                    Span::styled(
                        format!("[{}] ", time),
                        Style::default().fg(Color::DarkGray),
                    ),
                    Span::styled(
                        "⚡ ",
                        Style::default().fg(Color::Cyan),
                    ),
                    Span::styled(
                        &m.content,
                        Style::default().fg(Color::Cyan).add_modifier(Modifier::ITALIC),
                    ),
                ])
            } else {
                let sender_color = if m.sender_name == app.username {
                    Color::Green
                } else {
                    Color::Yellow
                };

                Line::from(vec![
                    Span::styled(
                        format!("[{}] ", time),
                        Style::default().fg(Color::DarkGray),
                    ),
                    Span::styled(
                        format!("{}: ", m.sender_name),
                        Style::default().fg(sender_color).bold(),
                    ),
                    Span::raw(&m.content),
                ])
            };

            ListItem::new(content)
        })
        .collect();

    let messages_list = List::new(messages)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::White))
                .title(" Messages ")
                .title_alignment(Alignment::Left),
        )
        .style(Style::default().fg(Color::White));

    f.render_widget(messages_list, area);
}

fn draw_input(f: &mut Frame, app: &App, area: Rect) {
    let input_text = if app.input_mode == InputMode::Editing {
        format!(" {} ", app.input)
    } else {
        " Press 'i' to start typing ".to_string()
    };

    let border_color = if app.input_mode == InputMode::Editing {
        Color::Green
    } else {
        Color::Gray
    };

    let input = Paragraph::new(input_text)
        .style(Style::default().fg(Color::White))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(border_color))
                .title(if app.input_mode == InputMode::Editing {
                    " Input (ESC to exit) "
                } else {
                    " Input "
                }),
        );

    f.render_widget(input, area);

    if app.input_mode == InputMode::Editing {
        f.set_cursor_position((area.x + app.input.len() as u16 + 2, area.y + 1));
    }
}

fn draw_status(f: &mut Frame, app: &App, area: Rect) {
    let status = Line::from(vec![
        Span::styled(" ID: ", Style::default().fg(Color::Cyan)),
        Span::styled(&app.peer_id, Style::default().fg(Color::Yellow)),
        Span::raw(" | "),
        Span::styled(
            "F1: Help",
            Style::default().fg(Color::Gray).add_modifier(Modifier::DIM),
        ),
        Span::raw(" | "),
        Span::styled(
            "Ctrl+C: Quit",
            Style::default().fg(Color::Gray).add_modifier(Modifier::DIM),
        ),
    ]);

    f.render_widget(Paragraph::new(status), area);
}

fn draw_help(f: &mut Frame) {
    let area = centered_rect(60, 50, f.area());

    let help_text = vec![
        Line::from(""),
        Line::from(vec![Span::styled(
            "P2P Decentralized Chat - Help",
            Style::default().fg(Color::Cyan).bold(),
        )]),
        Line::from(""),
        Line::from(vec![
            Span::styled("i", Style::default().fg(Color::Yellow).bold()),
            Span::raw(" - Enter input mode"),
        ]),
        Line::from(vec![
            Span::styled("ESC", Style::default().fg(Color::Yellow).bold()),
            Span::raw(" - Exit input mode"),
        ]),
        Line::from(vec![
            Span::styled("Enter", Style::default().fg(Color::Yellow).bold()),
            Span::raw(" - Send message"),
        ]),
        Line::from(vec![
            Span::styled("F1", Style::default().fg(Color::Yellow).bold()),
            Span::raw(" - Toggle help"),
        ]),
        Line::from(vec![
            Span::styled("Ctrl+C", Style::default().fg(Color::Yellow).bold()),
            Span::raw(" - Quit application"),
        ]),
        Line::from(""),
        Line::from(vec![Span::styled(
            "Features:",
            Style::default().fg(Color::Green).bold(),
        )]),
        Line::from("- Fully decentralized P2P chat"),
        Line::from("- No servers, no passwords required"),
        Line::from("- Automatic peer discovery on local network"),
        Line::from("- Unique peer ID for identification"),
        Line::from("- Encrypted connections"),
        Line::from(""),
        Line::from(vec![Span::styled(
            "Your Peer ID is shown in the status bar",
            Style::default().fg(Color::Cyan).italic(),
        )]),
        Line::from(""),
    ];

    let help = Paragraph::new(help_text)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::Cyan))
                .title(" Help "),
        )
        .alignment(Alignment::Left)
        .wrap(Wrap { trim: true });

    f.render_widget(Clear, area);
    f.render_widget(help, area);
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}
