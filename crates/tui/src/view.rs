use std::time::Instant;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

use crate::api::{Heading, clock_of};
use crate::app::{
    AGENDA_ROWS, AGENDA_TITLE, App, Body, COMMANDS, Entry, MailBox, ModelPicker, Page, Picker, SIDEBAR_WIDTH,
    Status, agenda_notice, agenda_start, ellipsize, mail_row, role_color, session_list,
};
use crate::palette::{
    BAR, BORDER, CARNELIAN, FAIENCE, FAINT, GOLD, GOLD_DIM, INK, MUTED, NIGHT, PAPYRUS, RULE, SURFACE,
};
use crate::reply::{CONTEXT_CELLS, Level, filled_cells, level, meters};

const SPINNER: [&str; 4] = ["◐", "◓", "◑", "◒"];
const KEYS: [(&str, &str); 4] =
    [("^o", "sessions"), ("^n", "new session"), ("^b", "sidebar"), ("^q", "quit")];

fn fg(color: Color) -> Style {
    Style::new().fg(color)
}

pub fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    frame.render_widget(Block::new().style(Style::new().bg(NIGHT).fg(PAPYRUS)), area);
    let [top, body, footer] =
        Layout::vertical([Constraint::Length(1), Constraint::Fill(1), Constraint::Length(1)]).areas(area);
    top_bar(frame, app, top);
    footer_keys(frame, app, footer);
    let main = if app.sidebar_shown() {
        let [side, main] =
            Layout::horizontal([Constraint::Length(SIDEBAR_WIDTH), Constraint::Fill(1)]).areas(body);
        sidebar(frame, app, side);
        main
    } else {
        body
    };
    let [transcript_area, input_area] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(main);
    transcript(frame, app, transcript_area.inner(Margin::new(1, 0)));
    prompt(frame, app, input_area);
    if let Some(picker) = &app.picker {
        session_picker(frame, picker, area);
    }
    if let Some(picker) = &app.model_picker {
        model_picker_card(frame, picker, area);
    }
    if let Some(page) = &app.page {
        page_card(frame, page, body);
    }
    if let Some(mail) = &app.mail {
        mail_card(frame, mail, body);
    }
    if let Some((text, _)) = &app.toast {
        toast(frame, text, body);
    }
}

fn top_bar(frame: &mut Frame, app: &App, area: Rect) {
    let mut brand = vec![
        Span::styled("◇ ", fg(GOLD)),
        Span::styled(app.assistant_name.clone(), fg(PAPYRUS).add_modifier(Modifier::BOLD)),
    ];
    if let Some(s) = &app.session {
        brand.push(Span::styled(format!("  {}", s.label()), fg(FAINT)));
        if let Some(thread) = &s.thread {
            brand.push(Span::styled(format!(" · {thread}"), fg(FAINT)));
        }
    }
    let (status, label) = app.status();
    let mut state = Vec::new();
    if let Some(memory) = app.memory_label() {
        state.push(Span::styled(memory, fg(CARNELIAN).add_modifier(Modifier::BOLD)));
        state.push(Span::styled("  │ ", fg(RULE)));
    }
    state.extend([
        Span::styled("● ", fg(state_color(status))),
        Span::styled(label, fg(MUTED)),
        Span::styled("  │ ", fg(RULE)),
        Span::styled(app.clock.clone(), fg(MUTED)),
    ]);
    let state = Line::from(state);
    let bar = area.inner(Margin::new(1, 0));
    frame.render_widget(Block::new().style(Style::new().bg(BAR).fg(MUTED)), area);
    let [left, right] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(state.width() as u16)]).areas(bar);
    frame.render_widget(Paragraph::new(Line::from(brand)), left);
    frame.render_widget(Paragraph::new(state), right);
}

fn state_color(status: Status) -> Color {
    match status {
        Status::Idle => FAIENCE,
        Status::Working => GOLD,
        Status::Error => CARNELIAN,
    }
}

fn footer_keys(frame: &mut Frame, app: &App, area: Rect) {
    let overlay =
        app.page.is_some() || app.mail.is_some() || app.picker.is_some() || app.model_picker.is_some();
    let esc = if app.replying() && !overlay { "interrupt" } else { "back" };
    let spans: Vec<Span> = [("esc", esc)]
        .iter()
        .chain(&KEYS)
        .flat_map(|(k, what)| {
            [Span::styled(format!(" {k} "), fg(GOLD).bg(BAR)), Span::styled(format!(" {what}  "), fg(MUTED))]
        })
        .collect();
    frame.render_widget(Paragraph::new(Line::from(spans)).style(Style::new().bg(SURFACE)), area);
}

/// A register header: the name, then a hairline out to the edge.
fn side_title(label: &str, width: u16) -> Line<'static> {
    let room = (width as usize).saturating_sub(label.chars().count() + 1);
    Line::from(vec![
        Span::styled(label.to_string(), fg(GOLD_DIM).add_modifier(Modifier::BOLD)),
        Span::styled(format!(" {}", "─".repeat(room)), fg(RULE)),
    ])
}

fn bullet(label: &str) -> Vec<Span<'static>> {
    vec![Span::styled("· ", fg(FAINT)), Span::styled(format!("{label:<9}"), fg(MUTED))]
}

fn meter(percent: u32) -> Span<'static> {
    let filled = filled_cells(percent);
    let color = match level(percent) {
        Level::Ok => FAIENCE,
        Level::Filling => GOLD,
        Level::Full => CARNELIAN,
    };
    Span::styled(format!("{}{}", "▰".repeat(filled), "▱".repeat(CONTEXT_CELLS - filled)), fg(color))
}

fn sidebar(frame: &mut Frame, app: &App, area: Rect) {
    let block =
        Block::new().borders(Borders::RIGHT).border_style(fg(BORDER)).style(Style::new().bg(SURFACE).fg(INK));
    let inner = block.inner(area).inner(Margin::new(2, 1));
    frame.render_widget(block, area);
    frame.render_widget(Paragraph::new(sidebar_lines(app, inner.width)), inner);
}

fn sidebar_lines(app: &App, width: u16) -> Vec<Line<'static>> {
    let room = width as usize;
    let mut out = vec![side_title("SESSION", width)];
    match &app.session {
        Some(s) => {
            out.push(Line::styled(ellipsize(&s.label(), room), fg(PAPYRUS)));
            if let Some(thread) = &s.thread {
                let mut row = bullet("thread");
                row.push(Span::styled(ellipsize(thread, room.saturating_sub(11)), fg(PAPYRUS)));
                out.push(Line::from(row));
            }
            let mut row = bullet("opened");
            row.push(Span::styled(clock_of(&s.opened_at.value), fg(PAPYRUS)));
            out.push(Line::from(row));
        }
        None => out.push(Line::styled("(none open)", fg(FAINT))),
    }
    out.push(Line::from(vec![
        Span::styled("● ", fg(if app.stream_live { FAIENCE } else { FAINT })),
        Span::raw(if app.stream_live { "live text on" } else { "live text off" }),
    ]));

    out.push(Line::raw(""));
    out.push(side_title("METERS", width));
    match app.stats.as_ref().and_then(meters) {
        Some(m) => {
            let mut row = bullet("context");
            row.push(Span::styled(format!("{}% ", m.context_percent), fg(MUTED)));
            row.push(meter(m.context_percent));
            out.push(Line::from(row));
            if m.tokens_per_second > 0 {
                let mut row = bullet("speed");
                row.push(Span::styled(format!("{} tok/s", m.tokens_per_second), fg(PAPYRUS)));
                out.push(Line::from(row));
            }
        }
        None => out.push(Line::styled("(after the next reply)", fg(FAINT))),
    }

    out.push(Line::raw(""));
    out.push(side_title("OPEN SESSIONS", width));
    let items = session_list(&app.sessions, app.session.as_ref());
    if items.is_empty() {
        out.push(Line::styled("(none yet)", fg(FAINT)));
    }
    let current = app.session_id();
    for (id, label) in items {
        let here = id.is_none() || id == current;
        out.push(Line::from(vec![
            Span::styled(if here { "● " } else { "○ " }, fg(if here { GOLD } else { FAINT })),
            Span::styled(ellipsize(&label, room.saturating_sub(2)), fg(if here { PAPYRUS } else { MUTED })),
        ]));
    }

    out.push(Line::raw(""));
    out.push(side_title("AGENDA", width));
    match agenda_notice(app.calendar.as_ref()) {
        Some(notice) => out.push(Line::styled(notice, fg(FAINT))),
        None => {
            for event in app.calendar.iter().flat_map(|c| c.events.iter().flatten()).take(AGENDA_ROWS) {
                out.push(Line::from(vec![
                    Span::styled(format!("{} ", agenda_start(event)), fg(MUTED)),
                    Span::styled(ellipsize(&event.title, AGENDA_TITLE), fg(FAIENCE)),
                ]));
            }
        }
    }

    out.push(Line::raw(""));
    out.push(side_title("BACKEND", width));
    out.push(Line::styled(ellipsize(&app.base_url, room), fg(MUTED)));
    if let Some(e) = &app.backend_error {
        out.push(Line::styled(ellipsize(e, room), fg(CARNELIAN)));
    }
    out
}

fn waiting_line(since: Instant, now: Instant) -> Line<'static> {
    let elapsed = now.saturating_duration_since(since).as_secs_f64();
    Line::from(vec![
        Span::styled(SPINNER[(elapsed * 4.0) as usize % SPINNER.len()], fg(GOLD)),
        Span::styled(format!("  {}s · waiting for the reply…", elapsed as u64), fg(GOLD_DIM)),
    ])
}

fn entry_lines(entry: &Entry, height: u16, out: &mut Vec<Line<'static>>) {
    match entry {
        Entry::Spacer => out.extend((0..height.saturating_sub(2)).map(|_| Line::raw(""))),
        Entry::Chat { role, label, when, body, meta, interrupted } => {
            if !out.is_empty() {
                out.push(Line::raw(""));
            }
            if !label.is_empty() {
                let style = role_color(*role)
                    .map_or(Style::new().add_modifier(Modifier::DIM), |c| fg(c).add_modifier(Modifier::BOLD));
                let mut stamp = Line::from(vec![
                    Span::styled(label.clone(), style),
                    Span::styled(format!(" · {when}"), fg(FAINT)),
                ]);
                if !meta.is_empty() {
                    stamp.push_span(Span::styled(format!(" · {meta}"), fg(FAINT)));
                }
                out.push(stamp);
            }
            match body {
                Body::Streaming(text) => out.extend(text.split('\n').map(|l| Line::raw(l.to_string()))),
                Body::Lines(lines) => out.extend(lines.iter().cloned()),
            }
            if *interrupted {
                out.push(Line::styled("  ⎿ Interrupted", fg(FAINT)));
            }
        }
    }
}

fn transcript(frame: &mut Frame, app: &App, area: Rect) {
    let mut lines = Vec::new();
    for entry in &app.entries {
        entry_lines(entry, area.height, &mut lines);
    }
    let draft = app.draft_entry();
    if let Some(entry) = &draft {
        entry_lines(entry, area.height, &mut lines);
    } else if let Some(since) = app.waiting_since {
        lines.push(Line::raw(""));
        lines.push(waiting_line(since, app.now));
    }
    let paragraph = Paragraph::new(lines).wrap(Wrap { trim: false });
    let total = paragraph.line_count(area.width);
    let overflow = total.saturating_sub(area.height as usize);
    let top = overflow - app.scroll_back.min(overflow);
    frame.render_widget(paragraph.scroll((top.min(u16::MAX as usize) as u16, 0)), area);
}

/// One line that scrolls sideways; pasted newlines show as ↵.
fn prompt(frame: &mut Frame, app: &App, area: Rect) {
    let [mark, field] = Layout::horizontal([Constraint::Length(3), Constraint::Fill(1)]).areas(area);
    frame.render_widget(Paragraph::new(Span::styled(" ◇ ", fg(state_color(app.status().0)))), mark);
    let text: String = app.prompt.text().chars().map(|c| if c == '\n' { '↵' } else { c }).collect();
    let width = field.width.saturating_sub(1) as usize;
    let cursor = app.prompt.cursor();
    let skip = cursor.saturating_sub(width);
    let visible: String = text.chars().skip(skip).take(width).collect();
    let mut spans = vec![Span::styled(visible, fg(PAPYRUS))];
    if text.is_empty() {
        spans = vec![Span::styled("Message… ( / for commands )", fg(FAINT))];
    } else if let Some(s) = app.prompt.suggestion(&COMMANDS) {
        spans.push(Span::styled(s.chars().skip(text.chars().count()).collect::<String>(), fg(FAINT)));
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), field);
    if app.picker.is_none() && app.model_picker.is_none() && app.page.is_none() && app.mail.is_none() {
        let x = field.x + (cursor - skip) as u16;
        frame.set_cursor_position((x.min(field.right().saturating_sub(1)), field.y));
    }
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let w = width.min(area.width);
    let h = height.min(area.height);
    Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h)
}

fn session_picker(frame: &mut Frame, picker: &Picker, area: Rect) {
    let lines: Vec<Line> = picker
        .items
        .iter()
        .enumerate()
        .map(|(i, (id, label))| {
            let here = id.is_none() || *id == picker.current;
            let mut line = Line::from(vec![
                Span::styled(if here { "● " } else { "○ " }, fg(if here { GOLD } else { FAINT })),
                Span::styled(label.clone(), fg(if here { PAPYRUS } else { MUTED })),
            ]);
            if i == picker.selected {
                line = line.style(Style::new().bg(BORDER).add_modifier(Modifier::BOLD));
            }
            line
        })
        .collect();
    let width = picker.items.iter().map(|(_, l)| l.chars().count()).max().unwrap_or(0) as u16 + 8;
    let rect = centered(area, width.max(28), picker.items.len() as u16 + 2);
    let block = Block::bordered()
        .title(" ◈ OPEN SESSIONS ")
        .border_style(fg(GOLD_DIM))
        .style(Style::new().bg(SURFACE));
    let top = picker.selected.saturating_sub(rect.height.saturating_sub(3) as usize);
    frame.render_widget(Clear, rect);
    frame.render_widget(Paragraph::new(lines).block(block).scroll((top as u16, 0)), rect);
}

fn model_picker_card(frame: &mut Frame, picker: &ModelPicker, area: Rect) {
    let lines: Vec<Line> = picker
        .items
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let here = Some(name) == picker.current.as_ref();
            let mut line = Line::from(vec![
                Span::styled(if here { "● " } else { "○ " }, fg(if here { GOLD } else { FAINT })),
                Span::styled(name.clone(), fg(if here { PAPYRUS } else { MUTED })),
            ]);
            if i == picker.selected {
                line = line.style(Style::new().bg(BORDER).add_modifier(Modifier::BOLD));
            }
            line
        })
        .collect();
    let width = picker.items.iter().map(|n| n.chars().count()).max().unwrap_or(0) as u16 + 8;
    let rect = centered(area, width.max(28), picker.items.len() as u16 + 2);
    let block =
        Block::bordered().title(" ◈ MODELS ").border_style(fg(GOLD_DIM)).style(Style::new().bg(SURFACE));
    let top = picker.selected.saturating_sub(rect.height.saturating_sub(3) as usize);
    frame.render_widget(Clear, rect);
    frame.render_widget(Paragraph::new(lines).block(block).scroll((top as u16, 0)), rect);
}

fn mail_card(frame: &mut Frame, mail: &MailBox, area: Rect) {
    if let Some(page) = &mail.open {
        let rect = centered(area, area.width.saturating_sub(4).min(110), area.height.saturating_sub(2));
        let block = Block::bordered()
            .title(" ◈ MAIL ")
            .title_bottom(Line::styled(
                " ↑/↓ PgUp/PgDn scroll · d discuss in chat · esc back to the list ",
                fg(FAINT),
            ))
            .border_style(fg(GOLD_DIM))
            .style(Style::new().bg(SURFACE));
        frame.render_widget(Clear, rect);
        frame.render_widget(
            Paragraph::new(page.lines.clone())
                .block(block.padding(ratatui::widgets::Padding::horizontal(1)))
                .wrap(Wrap { trim: false })
                .scroll((page.scroll.min(u16::MAX as usize) as u16, 0)),
            rect,
        );
        return;
    }
    let rect = centered(area, area.width.saturating_sub(4).min(110), area.height.saturating_sub(2));
    let title = if mail.query.is_empty() {
        " ◈ MAIL · INBOX ".to_string()
    } else {
        format!(" ◈ MAIL · {} ", mail.query)
    };
    let mut hint = String::from(" ↑/↓ move · number ⏎ read · esc close ");
    if mail.capped {
        hint = format!(" 200 most recent · {}", hint.trim_start());
    } else if mail.next.is_some() {
        hint = format!(" more below · {}", hint.trim_start());
    }
    if !mail.number.is_empty() {
        hint = format!(" go to {} ⏎ ", mail.number);
    }
    let block = Block::bordered()
        .title(title)
        .title_bottom(Line::styled(hint, fg(FAINT)))
        .border_style(fg(GOLD_DIM))
        .style(Style::new().bg(SURFACE));
    let lines: Vec<Line> = if mail.items.is_empty() {
        vec![Line::styled("(nothing found)", fg(MUTED))]
    } else {
        mail.items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                let line =
                    Line::styled(mail_row(i + 1, item), fg(if i == mail.selected { PAPYRUS } else { MUTED }));
                if i == mail.selected {
                    line.style(Style::new().bg(BORDER).add_modifier(Modifier::BOLD))
                } else {
                    line
                }
            })
            .collect()
    };
    let top = mail.selected.saturating_sub(rect.height.saturating_sub(3) as usize);
    frame.render_widget(Clear, rect);
    frame.render_widget(Paragraph::new(lines).block(block).scroll((top as u16, 0)), rect);
}

fn page_card(frame: &mut Frame, page: &Page, area: Rect) {
    let rect = centered(area, area.width.saturating_sub(4).min(110), area.height.saturating_sub(2));
    let block = Block::bordered()
        .title(format!(" ◈ {} ", page.title))
        .title_bottom(Line::styled(" ↑/↓ PgUp/PgDn scroll · esc close ", fg(FAINT)))
        .border_style(fg(GOLD_DIM))
        .style(Style::new().bg(SURFACE));
    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(page.lines.clone())
            .block(block.padding(ratatui::widgets::Padding::horizontal(1)))
            .wrap(Wrap { trim: false })
            .scroll((page.scroll.min(u16::MAX as usize) as u16, 0)),
        rect,
    );
}

fn toast(frame: &mut Frame, text: &str, area: Rect) {
    let width = Line::raw(text).width() as u16 + 4;
    let rect = Rect::new(area.right().saturating_sub(width + 1), area.y + 1, width.min(area.width), 3);
    frame.render_widget(Clear, rect);
    frame.render_widget(
        Paragraph::new(Span::styled(text.to_string(), fg(GOLD)))
            .block(Block::bordered().border_style(fg(GOLD_DIM)).style(Style::new().bg(SURFACE))),
        rect,
    );
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::crossterm::event::{KeyCode, KeyEvent};

    use super::*;
    use crate::api::{
        Calendar, CalendarEvent, FailureReason, Instant as Stamp, MessageId, ReplyEvent, ReplyEventKind,
        ReplyStats, Session, SessionId, SessionSummary,
    };
    use crate::app::{Effect, Event};

    fn app(width: u16) -> App {
        let mut app = App::new("http://127.0.0.1:8080", Instant::now(), "09:30".into());
        app.handle(Event::Resize(width));
        app
    }

    fn render(app: &App, width: u16, height: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| draw(f, app)).unwrap();
        terminal.backend().buffer().clone()
    }

    fn rows(buf: &Buffer) -> Vec<String> {
        (0..buf.area.height)
            .map(|y| {
                (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect::<String>().trim_end().to_string()
            })
            .collect()
    }

    fn text(app: &App, width: u16, height: u16) -> String {
        rows(&render(app, width, height)).join("\n")
    }

    fn session(title: &str) -> Session {
        Session {
            session_id: SessionId { value: "s-1".into() },
            opened_at: Stamp { value: "x".into() },
            title: Some(title.into()),
            ..Default::default()
        }
    }

    fn summary(id: &str, title: &str) -> SessionSummary {
        SessionSummary {
            session_id: SessionId { value: id.into() },
            opened_at: Stamp { value: "x".into() },
            title: Some(title.into()),
            ..Default::default()
        }
    }

    #[test]
    fn narrow_screen_snapshot() {
        let app = app(60);
        assert_eq!(
            rows(&render(&app, 60, 12)),
            vec![
                " ◇ Milo                                    ● ready  │ 09:30",
                " ◇────────────◇",
                " p e r s o n a l   a s s i s t a n t",
                "",
                " · backend http://127.0.0.1:8080",
                "",
                " type /help for commands and keys",
                "",
                "",
                "",
                " ◇ Message… ( / for commands )",
                " esc  back   ^o  sessions   ^n  new session   ^b  sidebar",
            ]
        );
    }

    #[test]
    fn the_mail_list_numbers_its_rows_marks_the_cap_and_a_mail_opens_over_it() {
        use crate::api::{MailListing, MailMessage, MailSummary};
        let mut app = app(100);
        app.handle(Event::Mail(Ok(MailListing {
            configured: true,
            messages: vec![MailSummary {
                id: "m1".into(),
                from: "Anna de Vries <anna@example.com>".into(),
                subject: "Viewing on Thursday".into(),
                date: "Tue, 10 Nov 2026 09:12:00 +0100".into(),
                snippet: "s".into(),
            }],
            next: None,
            capped: true,
        })));
        let list = text(&app, 100, 20);
        assert!(list.contains("MAIL · INBOX") && list.contains("200 most recent"), "{list}");
        assert!(list.contains("  1  Anna de Vries") && list.contains("Viewing on Thursday"), "{list}");

        app.mail.as_mut().unwrap().waiting = true;
        app.handle(Event::MailRead(Ok(MailMessage {
            id: "m1".into(),
            account: "gmail".into(),
            from: "Anna <anna@example.com>".into(),
            to: "me@example.com".into(),
            subject: "Viewing on Thursday".into(),
            date: "Tue, 10 Nov 2026 09:12:00 +0100".into(),
            body: "See you at 14:00".into(),
            truncated: false,
            in_inbox: true,
            archived: false,
            in_spam: false,
        })));
        let read = text(&app, 100, 20);
        assert!(
            read.contains("See you at 14:00") && read.contains("d discuss in chat · esc back to the list"),
            "{read}"
        );
    }

    #[test]
    fn the_top_bar_warns_while_the_model_has_no_memory() {
        let mut app = app(120);
        app.handle(Event::Health(Ok(crate::api::ModelHealth {
            shortfall: Some(crate::api::MemoryShortfall { model: "gemma".into(), ..Default::default() }),
            waiting: 1,
        })));
        assert!(text(&app, 120, 30).contains("MEM ✗ · 1 waiting"));
        app.handle(Event::Health(Ok(crate::api::ModelHealth::default())));
        assert!(!text(&app, 120, 30).contains("MEM ✗"));
    }

    #[test]
    fn wide_screen_shows_the_registers() {
        let mut app = app(120);
        app.handle(Event::Shown(Ok(Session { thread: Some("Work".into()), ..session("Pay rise") })));
        app.handle(Event::Sessions(Ok(vec![summary("s-1", "Pay rise")])));
        app.handle(Event::StreamUp);
        app.handle(Event::Calendar(Ok(Calendar {
            configured: true,
            events: Some(vec![CalendarEvent {
                title: "Quarterly planning review".into(),
                start: Stamp { value: "2026-10-26T09:30:00+01:00".into() },
                all_day: false,
                ..Default::default()
            }]),
        })));
        app.handle(Event::Reply(ReplyEvent {
            kind: ReplyEventKind::DELTA,
            session_id: SessionId { value: "s-1".into() },
            answers: vec![MessageId { value: "m".into() }],
            text: "Why".into(),
            stats: ReplyStats {
                prompt_tokens: 5440,
                completion_tokens: 1,
                window: 16000,
                tokens_per_second: 23.4,
            },
            ..Default::default()
        }));
        let text = text(&app, 120, 30);
        for want in [
            "Milo  Pay rise · Work",
            "SESSION ───",
            "· thread   Work",
            "● live text on",
            "context  34% ▰▰▰▱▱▱▱▱",
            "speed    23 tok/s",
            "● Pay rise",
            "AGENDA ───",
            "10-26 09:30   Quarterly plan…",
            "http://127.0.0.1:8080",
            "Milo · 09:30",
            "Why",
        ] {
            assert!(text.contains(want), "missing {want:?} in\n{text}");
        }
    }

    #[test]
    fn the_spinner_turns_while_the_reply_is_awaited() {
        let mut app = app(60);
        app.handle(Event::Shown(Ok(session("Pay rise"))));
        app.handle(Event::Paste("hello".into()));
        app.handle(Event::Key(KeyEvent::from(KeyCode::Enter)));
        let later = app.now + Duration::from_secs(9);
        app.handle(Event::Tick { now: later, clock: "09:31".into() });
        let text = text(&app, 60, 16);
        assert!(text.contains("9s · waiting for the reply…"), "{text}");
        assert!(text.contains("● waiting for the reply") && text.contains("you · 09:30 · sending"), "{text}");
    }

    #[test]
    fn the_footer_offers_esc_interrupt_while_the_reply_runs_and_a_stopped_reply_says_so() {
        let mut app = app(60);
        app.handle(Event::Shown(Ok(session("Pay rise"))));
        app.handle(Event::Paste("hello".into()));
        let [Effect::Send(batch)] = &app.handle(Event::Key(KeyEvent::from(KeyCode::Enter)))[..] else {
            panic!()
        };
        assert!(text(&app, 60, 16).contains(" esc  interrupt "));
        app.handle(Event::Reply(ReplyEvent {
            kind: ReplyEventKind::FAILED,
            session_id: SessionId { value: "s-1".into() },
            answers: vec![batch.messages[0].message_id.clone()],
            failure: Some(FailureReason::CANCELLED),
            ..Default::default()
        }));
        let text = text(&app, 60, 16);
        assert!(text.contains("hello\n   ⎿ Interrupted") && text.contains(" esc  back "), "{text}");
        assert!(!text.contains("waiting for the reply"), "{text}");
    }

    #[test]
    fn the_notebook_page_covers_the_transcript() {
        let mut app = app(80);
        app.handle(Event::Notebook(Ok("# Session log\n\n- I bike to work".into())));
        let text = text(&app, 80, 16);
        assert!(
            text.contains("◈ NOTEBOOK") && text.contains("• I bike to work") && text.contains("esc close"),
            "{text}"
        );
    }

    #[test]
    fn the_picker_marks_the_session_on_screen() {
        let mut app = app(60);
        app.handle(Event::Shown(Ok(session("Pay rise"))));
        app.handle(Event::Sessions(Ok(vec![summary("s-2", "Move"), summary("s-1", "Pay rise")])));
        app.handle(Event::Key(KeyEvent::new(
            KeyCode::Char('o'),
            ratatui::crossterm::event::KeyModifiers::CONTROL,
        )));
        let text = text(&app, 60, 16);
        assert!(
            text.contains("◈ OPEN SESSIONS") && text.contains("○ Move") && text.contains("● Pay rise"),
            "{text}"
        );
    }
}
