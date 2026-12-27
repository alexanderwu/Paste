//! Filters and ranks snippets.

use crate::files::Kind;
use nucleo_matcher::{
    Config, Matcher, Utf32Str,
    pattern::{AtomKind, CaseMatching, Normalization, Pattern},
};
use serde::Serialize;
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
};

const MAX_ROWS: usize = 200;
const MAX_CHIPS: usize = 20;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Snippet {
    pub id: String,
    pub title: String,
    pub path: String,
    pub kind: Kind,
    pub tags: Vec<String>,
    /// Set when another snippet has the same title.
    pub folder: Option<String>,
    /// Changes when the file does. A string, as it is too long for JavaScript.
    pub modified: String,
}

#[derive(Debug, Serialize)]
pub struct Results {
    pub snippets: Vec<Snippet>,
    pub total: usize,
    pub chips: Vec<Chip>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Chip {
    pub tag: String,
    pub active: bool,
}

/// Expects snippets in title order, which breaks ties.
pub fn search(snippets: &[Snippet], usage: &HashMap<String, f64>, query: &str) -> Results {
    let (active, text) = parse(query);
    let pattern = Pattern::new(
        &text,
        CaseMatching::Ignore,
        Normalization::Smart,
        AtomKind::Fuzzy,
    );
    let mut matcher = Matcher::new(Config::DEFAULT);
    let mut buffer = Vec::new();
    let mut matches: Vec<_> = snippets
        .iter()
        .filter(|snippet| active.iter().all(|tag| snippet.tags.contains(tag)))
        .filter_map(|snippet| {
            let title = Utf32Str::new(&snippet.title, &mut buffer);
            let score = pattern.score(title, &mut matcher)?;
            let usage = usage.get(&snippet.id).copied().unwrap_or(0.0);
            Some((score, usage, snippet))
        })
        .collect();
    matches.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));

    let mut counts: HashMap<&str, usize> = HashMap::new();
    for tag in matches.iter().flat_map(|(_, _, snippet)| &snippet.tags) {
        if !active.contains(tag) {
            *counts.entry(tag).or_default() += 1;
        }
    }
    let mut common: Vec<_> = counts.into_iter().collect();
    common.sort_by_key(|&(tag, count)| (Reverse(count), tag));
    let common = common.into_iter().take(MAX_CHIPS).map(|(tag, _)| Chip {
        tag: tag.to_owned(),
        active: false,
    });

    Results {
        total: matches.len(),
        chips: active
            .iter()
            .map(|tag| Chip {
                tag: tag.clone(),
                active: true,
            })
            .chain(common)
            .collect(),
        snippets: matches
            .into_iter()
            .take(MAX_ROWS)
            .map(|(_, _, snippet)| snippet.clone())
            .collect(),
    }
}

/// Splits `#tag` and `#"two words"` from the title terms. `toggleTag` in
/// `src/tags.ts` follows the same rules.
fn parse(query: &str) -> (Vec<String>, String) {
    let mut tags = Vec::new();
    let mut terms = Vec::new();
    let mut rest = query.trim_start();
    while !rest.is_empty() {
        let tag;
        if let Some(quoted) = rest.strip_prefix("#\"") {
            (tag, rest) = quoted.split_once('"').unwrap_or((quoted, ""));
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let (word, after) = rest.split_at(end);
            rest = after;
            match word.strip_prefix('#') {
                Some(name) => tag = name,
                None => {
                    terms.push(word);
                    tag = "";
                }
            }
        }
        let tag = normalize(tag);
        if !tag.is_empty() && !tags.contains(&tag) {
            tags.push(tag);
        }
        rest = rest.trim_start();
    }
    (tags, terms.join(" "))
}

/// Every folder between the root and the file is a tag.
pub fn folder_tags(path: &str) -> Vec<String> {
    let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut seen = HashSet::new();
    folder
        .split('/')
        .map(normalize)
        .filter(|tag| !tag.is_empty() && seen.insert(tag.clone()))
        .collect()
}

/// Cleans up tags typed by hand, leaving out those the folders already give.
pub fn manual_tags(tags: &[String], folder_tags: &[String]) -> Vec<String> {
    let mut clean = Vec::new();
    for tag in tags {
        // A quote or a leading # could not be typed as a filter.
        let tag = normalize(tag.replace('"', "").trim().trim_start_matches('#'));
        if !tag.is_empty() && !folder_tags.contains(&tag) && !clean.contains(&tag) {
            clean.push(tag);
        }
    }
    clean
}

/// Sorts "photo 2" before "photo 10" by padding the numbers.
pub fn sort_key(title: &str) -> String {
    let title = title.to_lowercase();
    let mut key = String::with_capacity(title.len() + 20);
    let mut rest = title.as_str();
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        key.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        key.push_str(&format!("{:0>20}", &rest[..end]));
        rest = &rest[end..];
    }
    key + rest
}

fn normalize(tag: &str) -> String {
    tag.trim().to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snippet(path: &str) -> Snippet {
        Snippet {
            id: path.into(),
            title: path.rsplit('/').next().unwrap().into(),
            path: path.into(),
            kind: Kind::Text,
            tags: folder_tags(path),
            folder: None,
            modified: String::new(),
        }
    }

    fn ids(paths: &[&str], usage: &[(&str, f64)], query: &str) -> Vec<String> {
        let snippets: Vec<_> = paths.iter().map(|path| snippet(path)).collect();
        let usage = usage.iter().map(|(id, u)| (id.to_string(), *u)).collect();
        let results = search(&snippets, &usage, query);
        results.snippets.into_iter().map(|s| s.id).collect()
    }

    #[test]
    fn parses_tags_and_terms() {
        let parsed = |query| {
            let (tags, text) = parse(query);
            (tags.join("|"), text)
        };
        let expect = |tags: &str, text: &str| (tags.to_string(), text.to_string());
        assert_eq!(
            parsed(r#"#"Work History" #personal cvr  ltr #PERSONAL"#),
            expect("work history|personal", "cvr ltr")
        );
        assert_eq!(parsed(r#" # c# #"open"#), expect("open", "c#"));
        assert_eq!(parsed(r#"#"a b"c"#), expect("a b", "c"));
        assert_eq!(parsed("  "), expect("", ""));
    }

    #[test]
    fn folders_become_tags_once() {
        assert_eq!(folder_tags("Work/ CVs /work/a.txt"), ["work", "cvs"]);
        assert!(folder_tags("a.txt").is_empty());
    }

    #[test]
    fn typed_tags_are_cleaned() {
        let typed = [" #CV ", "cv", "", "a \"b\"", "Work"].map(String::from);
        assert_eq!(manual_tags(&typed, &["work".into()]), ["cv", "a b"]);
    }

    #[test]
    fn numbers_sort_by_value() {
        let mut titles = ["photo 10", "Photo 2b", "photo", "photo 2a", "10", "9"];
        titles.sort_by_key(|title| sort_key(title));
        assert_eq!(
            titles,
            ["9", "10", "photo", "photo 2a", "Photo 2b", "photo 10"]
        );
    }

    #[test]
    fn needs_every_tag_and_every_term() {
        let paths = [
            "Work History/Personal/Cover letter",
            "Work History/Cover letter",
            "Personal/Address",
        ];
        let query = r##"#"work history" #personal cvr ltr"##;
        assert_eq!(ids(&paths, &[], query), [paths[0]]);
        assert_eq!(ids(&paths, &[], "cvr ltr"), paths[..2]);
        assert!(ids(&paths, &[], "#pers").is_empty(), "tags are exact");
    }

    #[test]
    fn usage_orders_equal_matches_but_not_better_ones() {
        let paths = ["a", "b", "cover letter", "discover better"];
        assert_eq!(
            ids(&paths, &[("b", 1.0)], ""),
            ["b", "a", paths[2], paths[3]]
        );
        let usage = [("discover better", 9.0)];
        assert_eq!(ids(&paths, &usage, "cover")[0], "cover letter");
    }

    #[test]
    fn active_chips_come_first_then_common_ones() {
        let snippets: Vec<_> = ["x/a/1", "x/b/2", "x/b/3", "y/4"].map(snippet).into();
        let results = search(&snippets, &HashMap::new(), "#x");
        let chips: Vec<_> = results.chips.iter().map(|c| (&*c.tag, c.active)).collect();
        assert_eq!(chips, [("x", true), ("b", false), ("a", false)]);
    }

    #[test]
    fn long_results_are_cut_but_counted() {
        let snippets: Vec<_> = (0..300).map(|i| snippet(&i.to_string())).collect();
        let results = search(&snippets, &HashMap::new(), "");
        assert_eq!((results.snippets.len(), results.total), (200, 300));
    }
}
