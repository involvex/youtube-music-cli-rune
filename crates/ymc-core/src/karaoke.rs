use crate::lyrics::{LyricLine, LyricWord};

const CHARS_PER_SECOND: f64 = 15.0;
const MAX_LINE_DURATION_S: f64 = 6.0;
const MIN_LINE_DURATION_S: f64 = 0.4;

#[derive(Debug, Clone, PartialEq)]
pub struct WordSpan {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

pub fn build_word_spans(line: &LyricLine, next_line_time: Option<f64>) -> Vec<WordSpan> {
    if let Some(words) = line.words.as_ref().filter(|w| !w.is_empty()) {
        let line_end = line
            .end_time
            .or(next_line_time)
            .unwrap_or(line.time + MAX_LINE_DURATION_S);
        return words
            .iter()
            .enumerate()
            .map(|(index, word)| WordSpan {
                text: word.text.clone(),
                start: word.time,
                end: words
                    .get(index + 1)
                    .map(|next| next.time)
                    .unwrap_or(line_end),
            })
            .collect();
    }
    let text = if line.text.is_empty() {
        "♪".to_string()
    } else {
        line.text.clone()
    };
    let gap_to_next = next_line_time
        .map(|next| next - line.time)
        .unwrap_or(MAX_LINE_DURATION_S);
    let natural = text.chars().count() as f64 / CHARS_PER_SECOND;
    let line_duration = natural
        .max(MIN_LINE_DURATION_S)
        .min(gap_to_next.max(MIN_LINE_DURATION_S))
        .min(MAX_LINE_DURATION_S);
    let tokens = split_keep_spaces(&text);
    let total_chars: usize = tokens
        .iter()
        .map(|t| t.chars().count())
        .sum::<usize>()
        .max(1);
    let mut consumed = 0usize;
    tokens
        .into_iter()
        .map(|token| {
            let start = line.time + (consumed as f64 / total_chars as f64) * line_duration;
            consumed += token.chars().count();
            let end = line.time + (consumed as f64 / total_chars as f64) * line_duration;
            WordSpan {
                text: token,
                start,
                end,
            }
        })
        .collect()
}

pub fn current_word_index(spans: &[WordSpan], current_time: f64) -> Option<usize> {
    spans
        .iter()
        .position(|span| current_time >= span.start && current_time < span.end)
        .or_else(|| {
            spans
                .iter()
                .enumerate()
                .rev()
                .find(|(_, span)| current_time >= span.start)
                .map(|(i, _)| i)
        })
}

fn split_keep_spaces(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_space = None;
    for ch in text.chars() {
        let space = ch.is_whitespace();
        match in_space {
            Some(prev) if prev == space => current.push(ch),
            Some(_) => {
                tokens.push(current);
                current = ch.to_string();
                in_space = Some(space);
            }
            None => {
                current.push(ch);
                in_space = Some(space);
            }
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

pub fn words_from_plain_line(line: &LyricLine) -> Vec<LyricWord> {
    build_word_spans(line, None)
        .into_iter()
        .map(|span| LyricWord {
            text: span.text,
            time: span.start,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_plain_line_into_timed_words() {
        let line = LyricLine {
            time: 10.0,
            text: "Hello world".into(),
            end_time: None,
            words: None,
        };
        let spans = build_word_spans(&line, Some(14.0));
        assert!(spans.iter().any(|s| s.text.contains("Hello")));
        assert_eq!(current_word_index(&spans, 10.0), Some(0));
    }
}
