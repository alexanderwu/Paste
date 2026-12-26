//! Fixed snippets for the M0 platform proof. M1 replaces them with scanned files.

use serde::Serialize;

#[derive(Clone, Copy)]
pub enum Content {
    Text(&'static str),
    Png(&'static [u8]),
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    Image,
}

#[derive(Debug, Serialize)]
pub struct Snippet {
    id: &'static str,
    title: &'static str,
    kind: Kind,
}

const SAMPLES: [(&str, &str, Content); 3] = [
    (
        "cover-letter",
        "Cover letter",
        Content::Text(include_str!("../samples/cover-letter.txt")),
    ),
    (
        "address",
        "Address",
        Content::Text(include_str!("../samples/address.txt")),
    ),
    (
        "transparent-logo",
        "Transparent logo",
        Content::Png(include_bytes!("../samples/transparent-logo.png")),
    ),
];

/// Case-insensitive substring match. Fuzzy matching arrives in M2.
pub fn search(query: &str) -> Vec<Snippet> {
    let query = query.trim().to_lowercase();
    SAMPLES
        .iter()
        .filter(|(_, title, _)| title.to_lowercase().contains(&query))
        .map(|&(id, title, content)| Snippet {
            id,
            title,
            kind: match content {
                Content::Text(_) => Kind::Text,
                Content::Png(_) => Kind::Image,
            },
        })
        .collect()
}

pub fn content(id: &str) -> Option<Content> {
    SAMPLES.iter().find(|s| s.0 == id).map(|s| s.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_ignores_case_and_surrounding_space() {
        let ids = |q| search(q).iter().map(|s| s.id).collect::<Vec<_>>();
        assert_eq!(ids("").len(), 3);
        assert_eq!(ids("  LETTER "), ["cover-letter"]);
        assert!(ids("missing").is_empty());
    }

    #[test]
    fn unknown_id_has_no_content() {
        assert!(content("nope").is_none());
    }
}
