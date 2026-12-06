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
}
