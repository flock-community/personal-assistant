use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::palette::{BAR, GOLD, INK, LAPIS, MUTED, PAPYRUS, RULE};

/// The subset an assistant reply uses.
pub fn render_markdown(text: &str) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let mut fence: Option<Vec<String>> = None;
    for raw in text.lines() {
        let trimmed = raw.trim_start();
        if trimmed.starts_with("```") {
            match fence.take() {
                Some(body) => out.extend(code_block(&body)),
                None => fence = Some(Vec::new()),
            }
            continue;
        }
        if let Some(body) = fence.as_mut() {
            body.push(raw.to_string());
            continue;
        }
        out.push(block_line(raw, trimmed));
    }
    if let Some(body) = fence {
        out.extend(code_block(&body));
    }
    while out.last().is_some_and(|l| l.width() == 0) {
        out.pop();
    }
    out
}

fn code_block(body: &[String]) -> Vec<Line<'static>> {
    body.iter().map(|l| Line::from(Span::styled(format!(" {l} "), Style::new().fg(INK).bg(BAR)))).collect()
}

fn block_line(raw: &str, trimmed: &str) -> Line<'static> {
    let indent = &raw[..raw.len() - trimmed.len()];
    let hashes = trimmed.chars().take_while(|&c| c == '#').count();
    if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
        let mut style = Style::new().fg(GOLD).add_modifier(Modifier::BOLD);
        if hashes == 1 {
            style = style.add_modifier(Modifier::UNDERLINED);
        }
        return Line::from(inline(trimmed[hashes..].trim(), style));
    }
    if trimmed.len() >= 3 && ['-', '*', '_'].iter().any(|&c| trimmed.chars().all(|x| x == c)) {
        return Line::styled("─".repeat(40), Style::new().fg(RULE));
    }
    if let Some(rest) = trimmed.strip_prefix("> ").or(trimmed.strip_prefix('>').filter(|r| r.is_empty())) {
        let mut spans = vec![Span::styled("▌ ", Style::new().fg(MUTED))];
        spans.extend(inline(rest, Style::new().fg(MUTED).add_modifier(Modifier::ITALIC)));
        return Line::from(spans);
    }
    for bullet in ["- ", "* ", "+ "] {
        if let Some(rest) = trimmed.strip_prefix(bullet) {
            let mut spans = vec![Span::raw(indent.to_string()), Span::styled("• ", Style::new().fg(GOLD))];
            spans.extend(inline(rest, Style::new()));
            return Line::from(spans);
        }
    }
    let mut spans = vec![Span::raw(indent.to_string())];
    spans.extend(inline(trimmed, Style::new()));
    Line::from(spans)
}

/// `**bold**`, `*italic*`, `` `code` `` and `[text](url)`; an unclosed marker stays literal.
fn inline(text: &str, base: Style) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    let flush = |plain: &mut String, spans: &mut Vec<Span<'static>>| {
        if !plain.is_empty() {
            spans.push(Span::styled(std::mem::take(plain), base));
        }
    };
    while let Some(c) = rest.chars().next() {
        let styled = match c {
            '`' => closed(rest, "`").map(|(inner, after)| {
                (vec![Span::styled(inner.to_string(), base.fg(PAPYRUS).bg(BAR))], after)
            }),
            '*' if rest.starts_with("**") => closed(rest, "**")
                .map(|(inner, after)| (inline(inner, base.add_modifier(Modifier::BOLD)), after)),
            '*' => closed(rest, "*")
                .map(|(inner, after)| (inline(inner, base.add_modifier(Modifier::ITALIC)), after)),
            '[' => link(rest).map(|(label, after)| {
                (inline(label, base.fg(LAPIS).add_modifier(Modifier::UNDERLINED)), after)
            }),
            _ => None,
        };
        match styled {
            Some((inner, after)) => {
                flush(&mut plain, &mut spans);
                spans.extend(inner);
                rest = after;
            }
            None => {
                plain.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    flush(&mut plain, &mut spans);
    spans
}

fn closed<'a>(s: &'a str, marker: &str) -> Option<(&'a str, &'a str)> {
    let body = &s[marker.len()..];
    let end = body.find(marker)?;
    (end > 0).then(|| (&body[..end], &body[end + marker.len()..]))
}

fn link(s: &str) -> Option<(&str, &str)> {
    let close = s.find("](")?;
    let end = s[close..].find(')')? + close;
    (close > 1).then(|| (&s[1..close], &s[end + 1..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(lines: &[Line]) -> Vec<String> {
        lines.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn blocks_render_without_their_markup() {
        let md = "# Title\n\n- a **bold** point\n  * nested\n> quote\n---\n1. counts on\n\n";
        assert_eq!(
            texts(&render_markdown(md)),
            vec!["Title", "", "• a bold point", "  • nested", "▌ quote", &"─".repeat(40), "1. counts on"]
        );
    }

    #[test]
    fn inline_styles_land_on_their_spans() {
        let line = &render_markdown("a **b** *c* `d` [e](http://x) f*")[0];
        let find = |t: &str| line.spans.iter().find(|s| s.content == t).unwrap().style;
        assert!(find("b").add_modifier.contains(Modifier::BOLD));
        assert!(find("c").add_modifier.contains(Modifier::ITALIC));
        assert_eq!(find("d").bg, Some(BAR));
        assert_eq!(find("e").fg, Some(LAPIS));
        assert_eq!(line.to_string(), "a b c d e f*", "an unclosed marker stays literal");
    }

    #[test]
    fn fences_keep_code_verbatim() {
        let md = "```rust\nlet *x* = 1;\n```";
        assert_eq!(texts(&render_markdown(md)), vec![" let *x* = 1; "]);
    }

    #[test]
    fn an_unclosed_fence_still_shows() {
        assert_eq!(texts(&render_markdown("```\nhalf")), vec![" half "]);
    }
}
