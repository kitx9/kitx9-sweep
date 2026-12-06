//! Small pieces shared by every screen.

use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Flex, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph, Wrap};

use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::{Lang, Risk};

use super::theme::Theme;

pub use crate::output::human_size;

/// A size as shown in a column: `~` marks an estimate.
pub fn size_label(bytes: u64, estimate: bool) -> String {
    if estimate {
        format!("~{}", human_size(bytes))
    } else {
        human_size(bytes)
    }
}

/// A coloured risk label, e.g. `Regenerable`.
pub fn risk_badge(theme: &Theme, lang: Lang, risk: Risk) -> Span<'static> {
    Span::styled(text(lang, &risk.label_key()), theme.risk(risk))
}

/// Shortens `path` to at most `max` characters: the home prefix becomes `~`,
/// then leading components are replaced by `…` (the tail is what identifies
/// an item).
pub fn shorten_path(path: &str, home: Option<&str>, max: usize) -> String {
    let mut shown = path.to_owned();
    if let Some(home) = home
        .map(|h| h.trim_end_matches(['/', '\\']))
        .filter(|h| !h.is_empty())
    {
        if let Some(rest) = path.strip_prefix(home) {
            if rest.is_empty() || rest.starts_with(['/', '\\']) {
                shown = format!("~{rest}");
            }
        }
    }
    let len = shown.chars().count();
    if len <= max {
        return shown;
    }
    if max == 0 {
        return String::new();
    }
    let keep: String = shown.chars().skip(len - (max - 1)).collect();
    // Start the tail at a component boundary when one is close enough.
    let tail = match keep.find(['/', '\\']) {
        Some(i) if i < keep.chars().count() / 2 => &keep[i..],
        _ => &keep[..],
    };
    format!("…{tail}")
}

/// Pads or truncates `s` to exactly `width` characters.
pub fn fit(s: &str, width: usize) -> String {
    let len = s.chars().count();
    if len <= width {
        let mut out = s.to_owned();
        out.extend(std::iter::repeat_n(' ', width - len));
        out
    } else if width == 0 {
        String::new()
    } else {
        let mut out: String = s.chars().take(width - 1).collect();
        out.push('…');
        out
    }
}

/// Right-aligns `s` in `width` characters (truncating from the right).
pub fn fit_right(s: &str, width: usize) -> String {
    let len = s.chars().count();
    if len >= width {
        fit(s, width)
    } else {
        format!("{}{s}", " ".repeat(width - len))
    }
}

/// One key hint: the key as typed and the message key of its description.
pub type Hint = (&'static str, &'static str);

/// The footer line of key hints, e.g. `Space toggle  a group  q quit`.
pub fn footer_hints(theme: &Theme, lang: Lang, hints: &[Hint]) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, (key, desc_key)) in hints.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("  "));
        }
        spans.push(Span::styled((*key).to_owned(), theme.accent()));
        spans.push(Span::styled(
            format!(" {}", text(lang, desc_key)),
            theme.dim(),
        ));
    }
    Line::from(spans)
}

/// A spinner glyph for `tick` (ASCII, so it works on every terminal).
pub fn spinner(tick: u64) -> char {
    ['|', '/', '-', '\\'][(tick / 2 % 4) as usize]
}

/// A rectangle of at most `width` x `height`, centred in `area`.
pub fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let [row] = Layout::vertical([Constraint::Max(height)])
        .flex(Flex::Center)
        .areas(area);
    let [rect] = Layout::horizontal([Constraint::Max(width)])
        .flex(Flex::Center)
        .areas(row);
    rect
}

/// A bordered overlay: clears the area, draws the frame and returns the
/// inner area.
pub fn popup(frame: &mut Frame, area: Rect, theme: &Theme, title: &str) -> Rect {
    frame.render_widget(Clear, area);
    let block = Block::bordered()
        .title(Line::styled(format!(" {title} "), theme.bold()))
        .border_style(theme.accent());
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
}

/// Estimates how many rows `lines` occupy when word-wrapped into `width` columns.
pub fn wrapped_height(lines: &[Line<'_>], width: u16) -> u16 {
    let w = width as usize;
    if w == 0 {
        return lines.len() as u16;
    }
    let mut total = 0usize;
    for line in lines {
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        if text.is_empty() {
            total += 1;
            continue;
        }
        let mut rows = 1usize;
        let mut col = 0usize;
        for token in text.split_inclusive(' ') {
            let trimmed = token.trim_end_matches(' ');
            let word_w = Span::raw(trimmed).width();
            let space_w = token.len() - trimmed.len();
            if col > 0 && col + word_w > w {
                rows += 1;
                col = 0;
            }
            if word_w > w {
                rows += (col + word_w - 1) / w;
                let rem = (col + word_w) % w;
                col = if rem == 0 { w } else { rem };
            } else {
                col += word_w;
            }
            if space_w > 0 {
                col = (col + space_w).min(w);
            }
        }
        total += rows;
    }
    total as u16
}

/// The "coming soon" panel of screens that are not built yet.
pub fn coming_soon(frame: &mut Frame, area: Rect, theme: &Theme, lang: Lang, label_key: &str) {
    let msg = format(
        lang,
        "tui.coming_soon",
        &[("screen", &text(lang, label_key))],
    );
    let area = centered(area, area.width, 3);
    frame.render_widget(
        Paragraph::new(Line::styled(msg, theme.dim()))
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true }),
        area,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_home_and_long_paths() {
        assert_eq!(
            shorten_path("/home/u/.cache/go-build", Some("/home/u"), 40),
            "~/.cache/go-build"
        );
        assert_eq!(
            shorten_path("/home/user2/x", Some("/home/u"), 40),
            "/home/user2/x"
        );
        assert_eq!(shorten_path("/home/u", Some("/home/u/"), 40), "~");
        assert_eq!(
            shorten_path(
                "C:\\Users\\u\\AppData\\Local\\Temp",
                Some("C:\\Users\\u"),
                40
            ),
            "~\\AppData\\Local\\Temp"
        );
        let s = shorten_path(
            "/home/u/Library/Developer/Xcode/DerivedData",
            Some("/home/u"),
            20,
        );
        assert!(s.chars().count() <= 20, "{s}");
        assert!(s.starts_with('…') && s.ends_with("DerivedData"), "{s}");
        assert_eq!(shorten_path("/a/b", None, 0), "");
    }

    #[test]
    fn fits_text_to_a_width() {
        assert_eq!(fit("ab", 4), "ab  ");
        assert_eq!(fit("abcdef", 4), "abc…");
        assert_eq!(fit_right("ab", 4), "  ab");
        assert_eq!(fit("é", 3), "é  ");
    }

    #[test]
    fn sizes_mark_estimates() {
        assert_eq!(size_label(2048, false), "2.0 KiB");
        assert_eq!(size_label(2048, true), "~2.0 KiB");
    }

    #[test]
    fn wrapped_height_counts_long_and_word_wrapped_lines() {
        let lines = vec![
            Line::raw("short"),
            Line::raw("1234567890"),
            Line::raw("12345678901"),
            Line::raw("hello world again"),
            Line::default(),
        ];
        assert_eq!(wrapped_height(&lines, 10), 1 + 1 + 2 + 3 + 1);
        assert_eq!(wrapped_height(&lines, 20), 5);
    }
}
