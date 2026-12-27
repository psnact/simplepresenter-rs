//! Importing lyrics captured from the built-in Google browser tab.

use std::collections::HashMap;

use serde_json::Value;

pub struct ImportedSong {
    pub title: String,
    pub author: String,
    pub lyrics: String,
}

fn clean_space(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_common_suffix(s: &str) -> &str {
    let mut out = s.trim();
    for sep in [" | ", " – ", " — "] {
        if let Some((head, _)) = out.split_once(sep) {
            out = head.trim();
        }
    }
    out
}

fn strip_lyrics_word(s: &str) -> String {
    let mut out = strip_common_suffix(s).trim().to_string();
    for prefix in ["lyrics:", "song lyrics:"] {
        if out.to_lowercase().starts_with(prefix) {
            out = out[prefix.len()..].trim().to_string();
        }
    }
    for suffix in [" lyrics", " song lyrics", " lyric video"] {
        if out.to_lowercase().ends_with(suffix) {
            let keep = out.len() - suffix.len();
            out = out[..keep].trim().to_string();
        }
    }
    out.trim_matches(['-', '|', ':', '–', '—'])
        .trim()
        .to_string()
}

fn smart_title_case(s: &str) -> String {
    let has_upper = s.chars().any(|c| c.is_uppercase());
    let has_lower = s.chars().any(|c| c.is_lowercase());
    if has_upper && has_lower {
        return s.to_string();
    }
    s.split_whitespace()
        .map(|word| {
            let mut out = String::new();
            let mut first_alpha = true;
            for c in word.chars() {
                if c.is_alphabetic() {
                    if first_alpha {
                        out.extend(c.to_uppercase());
                        first_alpha = false;
                    } else {
                        out.extend(c.to_lowercase());
                    }
                } else {
                    out.push(c);
                }
            }
            out
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn infer_title_artist(raw_title: &str, raw_artist: &str) -> (String, String) {
    let raw_title = clean_space(raw_title);
    let mut raw_artist = clean_space(raw_artist)
        .trim_start_matches(|c: char| c == '-' || c == '|')
        .trim()
        .to_string();
    for prefix in ["by ", "artist: ", "artist "] {
        if raw_artist.to_lowercase().starts_with(prefix) {
            raw_artist = raw_artist[prefix.len()..].trim().to_string();
        }
    }
    let mut title = String::new();
    let mut artist = raw_artist.clone();
    let s = strip_common_suffix(&raw_title).trim();
    let low = s.to_lowercase();

    if let Some(i) = low.find(" lyrics by ") {
        title = s[..i].trim().to_string();
        if artist.is_empty() {
            artist = s[i + " lyrics by ".len()..]
                .split(['-', '|', '–', '—'])
                .next()
                .unwrap_or_default()
                .trim()
                .to_string();
        }
    } else if let Some(i) = low.find(" by ") {
        let before = s[..i].trim();
        let after = s[i + 4..].trim();
        let after_low = after.to_lowercase();
        if after_low.ends_with(" lyrics")
            || after_low.contains(" lyrics -")
            || after_low.contains(" lyrics |")
        {
            title = strip_lyrics_word(before);
            if artist.is_empty() {
                artist = strip_lyrics_word(after);
            }
        } else if before.to_lowercase().ends_with(" lyrics") {
            title = strip_lyrics_word(before);
            if artist.is_empty() {
                artist = after
                    .split(['-', '|', '–', '—'])
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_string();
            }
        }
    }

    if title.is_empty() {
        if let Some((a, b)) = s.split_once(" - ") {
            let (a, b) = (a.trim(), b.trim());
            let a_low = a.to_lowercase();
            let b_low = b.to_lowercase();
            if a_low.ends_with(" lyrics") && !b.is_empty() {
                title = strip_lyrics_word(a);
                if artist.is_empty() {
                    artist = b.to_string();
                }
            } else if b_low.ends_with(" lyrics") || b_low.starts_with("lyrics ") {
                title = strip_lyrics_word(b);
                if artist.is_empty() {
                    artist = a.to_string();
                }
            }
        }
    }
    if title.is_empty() {
        title = strip_lyrics_word(s);
    }
    if title.is_empty() {
        title = "Untitled Song".into();
    }
    if matches!(
        artist.to_lowercase().as_str(),
        "google search" | "google" | "genius" | "azlyrics" | "musixmatch" | "youtube"
    ) {
        artist.clear();
    }
    (smart_title_case(&title), artist)
}

fn junk_line(line: &str, index: usize) -> bool {
    let low = line.to_lowercase();
    let exact = [
        "lyrics",
        "read more",
        "embed",
        "cancel",
        "advertisement",
        "sponsored",
        "submit corrections",
        "you might also like",
        "translation",
        "translations",
    ];
    if exact.contains(&low.as_str()) {
        return true;
    }
    if index <= 2 && low.ends_with(" lyrics") {
        return true;
    }
    low.starts_with("writer(s):")
        || low.starts_with("writers:")
        || low.starts_with("source:")
        || low.starts_with("report a problem")
        || low.starts_with("all lyrics are property")
        || low.starts_with("lyrics licensed")
        || low.starts_with("powered by")
        || low.contains("privacy policy")
        || low.contains("terms of use")
        || low.contains("cookie policy")
        || low.ends_with("contributors")
}

fn clean_rows(raw: &str) -> Vec<Option<String>> {
    let mut rows = Vec::new();
    for (index, line) in raw.replace('\r', "").lines().enumerate() {
        let line = clean_space(line);
        if line.is_empty() {
            if rows.last().is_some_and(|r: &Option<String>| r.is_some()) {
                rows.push(None);
            }
            continue;
        }
        if junk_line(&line, index) {
            continue;
        }
        rows.push(Some(line));
    }
    while rows.last().is_some_and(|r| r.is_none()) {
        rows.pop();
    }
    rows
}

fn header_kind(line: &str) -> Option<&'static str> {
    let t = line.trim();
    let bracketed = t.starts_with('[') && t.ends_with(']');
    let colon = t.ends_with(':');
    let inner = t
        .trim_start_matches(['[', '('])
        .trim_end_matches([']', ')', ':'])
        .trim();
    if inner.chars().count() > 30 && !bracketed && !colon {
        return None;
    }
    let low = inner.to_lowercase().replace('_', " ").replace('-', " ");
    let compact = clean_space(&low);
    let words = compact.split_whitespace().count();
    if words > 4 && !bracketed && !colon {
        return None;
    }
    for (prefix, kind) in [
        ("pre chorus", "pre-chorus"),
        ("prechorus", "pre-chorus"),
        ("instrumental", "instrumental"),
        ("interlude", "interlude"),
        ("chorus", "chorus"),
        ("refrain", "chorus"),
        ("hook", "chorus"),
        ("bridge", "bridge"),
        ("verse", "verse"),
        ("intro", "intro"),
        ("outro", "outro"),
        ("ending", "ending"),
        ("tag", "tag"),
    ] {
        if compact == prefix {
            return Some(kind);
        }
        if let Some(rest) = compact.strip_prefix(&format!("{prefix} ")) {
            let rest = rest.trim().trim_end_matches([':', '.']);
            let numbered = !rest.is_empty()
                && (rest.chars().all(|c| c.is_ascii_digit())
                    || rest
                        .strip_prefix("part ")
                        .is_some_and(|n| n.chars().all(|c| c.is_ascii_digit())));
            if numbered {
                return Some(kind);
            }
        }
    }
    None
}

#[derive(Clone)]
struct Block {
    kind: Option<&'static str>,
    lines: Vec<String>,
    repeated: bool,
}

#[derive(Clone)]
struct Unit {
    block: usize,
    kind: Option<&'static str>,
    lines: Vec<String>,
    parent_repeated: bool,
}

fn normalized_text(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn normalized(lines: &[String]) -> String {
    normalized_text(&lines.join(" "))
}

/// Split an unlabelled continuous lyric sheet by finding the longest repeated line
/// sequence. Song choruses are normally the repeated sequence; short repeated lyric
/// lines inside a verse are not enough on their own.
fn segment_unheaded_block(lines: &[String], title: &str) -> Vec<Block> {
    if lines.len() < 4 {
        return vec![Block {
            kind: None,
            lines: lines.to_vec(),
            repeated: false,
        }];
    }
    let title_key = normalized_text(title);
    let max_len = (lines.len() / 2).min(8);
    let mut best: Option<(usize, usize, Vec<usize>, bool)> = None;
    for len in 2..=max_len {
        let mut positions: HashMap<String, Vec<usize>> = HashMap::new();
        for start in 0..=lines.len() - len {
            positions
                .entry(normalized(&lines[start..start + len]))
                .or_default()
                .push(start);
        }
        for (key, found) in positions {
            let mut nonoverlap = Vec::new();
            let mut end = 0usize;
            for start in found {
                if start >= end {
                    nonoverlap.push(start);
                    end = start + len;
                }
            }
            if nonoverlap.len() < 2 {
                continue;
            }
            let title_hit = title_key.len() >= 3 && key.contains(&title_key);
            if !title_hit && len < 4 {
                continue;
            }
            let mut score = len * 10 + nonoverlap.len() * 3 + usize::from(title_hit) * 100;
            if title_hit && let Some(first) = nonoverlap.first() {
                let title_line =
                    (0..len).find(|i| normalized_text(&lines[first + i]).contains(&title_key));
                if title_line.is_some_and(|i| i < len / 2) {
                    score += 30;
                }
            }
            if nonoverlap.iter().all(|start| start % 4 == 0) {
                score += 15;
            }
            let better = best
                .as_ref()
                .is_none_or(|(best_score, best_len, _, best_title)| {
                    score > *best_score
                        || (score == *best_score
                            && (title_hit as u8, len) > (*best_title as u8, *best_len))
                });
            if better {
                best = Some((score, len, nonoverlap, title_hit));
            }
        }
    }
    let Some((_, chorus_len, starts, _)) = best else {
        return vec![Block {
            kind: None,
            lines: lines.to_vec(),
            repeated: false,
        }];
    };
    let mut chorus = vec![false; lines.len()];
    for start in starts {
        for i in start..(start + chorus_len).min(lines.len()) {
            chorus[i] = true;
        }
    }
    let mut out = Vec::new();
    let mut current = Vec::new();
    let mut current_chorus = chorus.first().copied().unwrap_or(false);
    for (line, is_chorus) in lines.iter().zip(chorus) {
        if is_chorus != current_chorus && !current.is_empty() {
            out.push(Block {
                kind: Some(if current_chorus { "chorus" } else { "verse" }),
                lines: std::mem::take(&mut current),
                repeated: false,
            });
        }
        current_chorus = is_chorus;
        current.push(line.clone());
    }
    if !current.is_empty() {
        out.push(Block {
            kind: Some(if current_chorus { "chorus" } else { "verse" }),
            lines: current,
            repeated: false,
        });
    }
    out
}

fn display_kind(kind: &str) -> String {
    crate::songs::display_name_for_type(kind)
}

/// Arrange imported lyrics as song-editor text: explicit labels, blank lines between
/// sections, and no more than two lyric lines in any section.
pub fn format_editor_lyrics(raw: &str) -> String {
    format_editor_lyrics_titled(raw, "")
}

fn format_editor_lyrics_titled(raw: &str, title: &str) -> String {
    let rows = clean_rows(raw);
    let mut blocks: Vec<Block> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    let mut kind: Option<&'static str> = None;
    let mut finish = |lines: &mut Vec<String>, kind: Option<&'static str>| {
        if !lines.is_empty() {
            blocks.push(Block {
                kind,
                lines: std::mem::take(lines),
                repeated: false,
            });
        }
    };
    for row in rows {
        match row {
            None => {
                finish(&mut lines, kind);
                kind = None;
            }
            Some(line) => {
                if let Some(k) = header_kind(&line) {
                    finish(&mut lines, kind);
                    kind = Some(k);
                } else {
                    lines.push(line);
                }
            }
        }
    }
    finish(&mut lines, kind);
    if blocks.len() == 1 && blocks.first().is_some_and(|b| b.kind.is_none()) {
        let source = blocks.first().map(|b| b.lines.clone()).unwrap_or_default();
        blocks = segment_unheaded_block(&source, title);
    }

    let mut counts: HashMap<String, usize> = HashMap::new();
    for block in &blocks {
        let key = normalized(&block.lines);
        if !key.is_empty() {
            *counts.entry(key).or_insert(0) += 1;
        }
    }
    let mut explicit_kinds: HashMap<String, &'static str> = HashMap::new();
    for block in &blocks {
        if let Some(kind) = block.kind {
            explicit_kinds
                .entry(normalized(&block.lines))
                .or_insert(kind);
        }
    }
    for block in &mut blocks {
        let key = normalized(&block.lines);
        block.repeated = counts.get(&key).copied().unwrap_or(0) >= 2;
        if block.kind.is_none()
            && block.repeated
            && let Some(kind) = explicit_kinds.get(&key)
        {
            block.kind = Some(kind);
        }
    }

    let mut units = Vec::new();
    for (block_index, block) in blocks.iter().enumerate() {
        for chunk in block.lines.chunks(2) {
            units.push(Unit {
                block: block_index,
                kind: block.kind,
                lines: chunk.to_vec(),
                parent_repeated: block.repeated,
            });
        }
    }

    let mut chunk_counts: HashMap<String, usize> = HashMap::new();
    for unit in &units {
        if unit.lines.len() >= 2 {
            *chunk_counts.entry(normalized(&unit.lines)).or_insert(0) += 1;
        }
    }

    let single_unheaded = blocks.len() == 1 && blocks.first().is_some_and(|b| b.kind.is_none());
    let mut verse_numbers: HashMap<usize, usize> = HashMap::new();
    let mut verse = 0usize;
    for (index, block) in blocks.iter().enumerate() {
        let verse_like = block.kind.map(|k| k == "verse").unwrap_or(!block.repeated);
        if verse_like {
            verse += 1;
            verse_numbers.insert(index, verse);
        }
    }

    let mut out = String::new();
    let mut last_marker = String::new();
    let mut single_verse = 0usize;
    let mut single_verse_lines = 0usize;
    for unit in units {
        let repeated_chunk = unit.lines.len() >= 2
            && chunk_counts
                .get(&normalized(&unit.lines))
                .copied()
                .unwrap_or(0)
                >= 2;
        let kind = match unit.kind {
            Some(k) => k,
            None if unit.parent_repeated || (!single_unheaded && repeated_chunk) => "chorus",
            None => "verse",
        };
        let verse_number = if single_unheaded {
            if kind == "verse" {
                if single_verse_lines == 0 || single_verse_lines >= 4 {
                    single_verse += 1;
                    single_verse_lines = 0;
                }
                single_verse_lines += unit.lines.len();
                single_verse
            } else {
                single_verse_lines = 0;
                single_verse.max(1)
            }
        } else {
            verse_numbers.get(&unit.block).copied().unwrap_or(1)
        };
        let marker = if kind == "verse" {
            format!("[Verse {verse_number}]")
        } else {
            format!("[{}]", display_kind(kind))
        };
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        if marker != last_marker {
            out.push_str(&marker);
            out.push('\n');
            last_marker = marker;
        }
        out.push_str(&unit.lines.join("\n"));
    }
    out
}

/// Parse the JSON object returned by the browser extraction script.
pub fn parse_import(json: &str) -> Result<ImportedSong, String> {
    if json.trim().is_empty() {
        return Err("No lyrics were found on this page.".into());
    }
    let value: Value =
        serde_json::from_str(json).map_err(|e| format!("Could not read the lyrics page: {e}"))?;
    if value.is_null() {
        return Err("No lyrics were found on this page.".into());
    }
    if let Some(error) = value.get("error").and_then(Value::as_str) {
        return Err(format!("Could not copy lyrics: {error}"));
    }
    let text = value
        .get("lyrics")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if text.trim().is_empty() {
        return Err("No lyrics were found on this page.".into());
    }
    let raw_title = value
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let raw_artist = value
        .get("artist")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let (title, author) = infer_title_artist(raw_title, raw_artist);
    let lyrics = format_editor_lyrics_titled(text, &title);
    if lyrics.trim().is_empty() {
        return Err("The page did not contain usable song lyrics.".into());
    }
    Ok(ImportedSong {
        title,
        author,
        lyrics,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_headers_and_two_line_sections() {
        let raw = "[Verse 1]\none\ntwo\nthree\nfour\n\n[Chorus]\nla\nla\n\none\ntwo\nthree\nfour";
        let out = format_editor_lyrics(raw);
        let sections = crate::songs::parse_editor_text(&out);
        assert!(sections.iter().all(|s| s.lines.len() <= 2));
        assert!(out.contains("[Verse 1]"));
        assert!(out.contains("[Chorus]"));
    }

    #[test]
    fn repeated_unlabeled_block_becomes_chorus() {
        let raw = "verse a\nverse b\n\nsing it\nagain\n\nverse c\nverse d\n\nsing it\nagain";
        let out = format_editor_lyrics(raw);
        assert!(out.contains("[Chorus]"));
        assert!(out.contains("[Verse 1]"));
        assert!(out.contains("[Verse 2]"));
    }

    #[test]
    fn unsegmented_verses_keep_four_line_groups() {
        let raw = "v1a\nv1b\nv1c\nv1d\nsing it\nagain\nloudly\nnow\nv2a\nv2b\nv2c\nv2d\nsing it\nagain\nloudly\nnow";
        let out = format_editor_lyrics(raw);
        assert_eq!(out.matches("[Verse 1]").count(), 1);
        assert_eq!(out.matches("[Verse 2]").count(), 1);
        assert!(out.contains("[Chorus]"));
    }

    #[test]
    fn continuous_lyrics_detect_the_title_chorus() {
        let raw = "You are here\nMoving in our midst\nI worship You\nI worship You\nYou are here\nWorking in this place\nI worship You\nI worship You\nAnd You are\nWay maker, miracle worker\nPromise keeper, light in the darkness\nMy God, that is who You are\nYou are here\nWiping every tear\nI worship You\nI worship You\nAnd You are\nWay maker, miracle worker\nPromise keeper, light in the darkness\nMy God, that is who You are";
        let out = format_editor_lyrics_titled(raw, "Way Maker");
        let first_chorus = out.find("[Chorus]").unwrap_or(usize::MAX);
        let title_line = out.find("Way maker").unwrap_or(usize::MAX);
        assert!(first_chorus < title_line);
        assert!(!out.contains("[Chorus]\nI worship You"));
    }

    #[test]
    fn infers_common_title_and_artist() {
        let json = r#"{"title":"way maker Lyrics - Sinach","lyrics":"line one\nline two"}"#;
        let song = parse_import(json).unwrap();
        assert_eq!(song.title, "Way Maker");
        assert_eq!(song.author, "Sinach");
    }
}
