//! One line on the idea of an opening (Step 10br), shortened from its page in the Wikibooks book
//! "Chess Opening Theory" (CC BY-SA 4.0, https://creativecommons.org/licenses/by-sa/4.0/). Each page
//! was read before its line was written, and the screen links to it. The lines live in
//! `data/openings-ideas.tsv`, which stays under the same licence.

use std::collections::HashMap;
use std::sync::OnceLock;

/// `opening<TAB>idea<TAB>title of the page`, one header line.
const IDEAS: &str = include_str!("../data/openings-ideas.tsv");

/// The idea of one opening and the page it comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Idea {
    pub text: &'static str,
    /// The title of the Wikibooks page.
    pub page: &'static str,
}

impl Idea {
    /// The address of the page.
    pub fn url(&self) -> String {
        format!(
            "https://en.wikibooks.org/wiki/{}",
            self.page.replace(' ', "_")
        )
    }
}

fn shipped() -> &'static HashMap<&'static str, Idea> {
    static MAP: OnceLock<HashMap<&'static str, Idea>> = OnceLock::new();
    MAP.get_or_init(|| {
        IDEAS
            .lines()
            .skip(1)
            .filter_map(|line| {
                let mut cols = line.split('\t');
                let (family, text, page) = (cols.next()?, cols.next()?, cols.next()?);
                Some((family, Idea { text, page }))
            })
            .collect()
    })
}

/// The idea of an opening; `None` when Wikibooks has no page on it.
pub fn idea(family: &str) -> Option<Idea> {
    shipped().get(family).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book_eval;
    use std::collections::HashSet;

    #[test]
    fn s10br_13_the_scotch_has_its_idea_and_its_page() {
        let scotch = idea("Scotch Game").unwrap();
        assert_eq!(scotch.text, "White looks to open up the centre.");
        assert_eq!(
            scotch.url(),
            "https://en.wikibooks.org/wiki/Chess_Opening_Theory/1._e4/1...e5/2._Nf3/2...Nc6/3._d4"
        );
        assert_eq!(idea("Tennison Gambit"), None, "Wikibooks has no page on it");
    }

    #[test]
    fn s10br_13_every_line_is_short_belongs_to_an_opening_and_names_its_page() {
        let families: HashSet<&str> = book_eval::lines().map(|l| l.family()).collect();
        assert_eq!(IDEAS.lines().skip(1).count(), shipped().len(), "one each");
        assert_eq!(shipped().len(), 108);
        for (family, i) in shipped() {
            assert!(families.contains(family), "{family}");
            assert!(i.text.len() <= 130, "{family}: {}", i.text);
            assert!(
                i.text.ends_with('.') && !i.text.contains('\''),
                "{family}: {}",
                i.text
            );
            assert!(
                i.page.starts_with("Chess Opening Theory/1. "),
                "{family}: {}",
                i.page
            );
        }
    }

    /// The page is about a position of the opening it stands for, not about another one.
    #[test]
    fn s10br_13_each_page_is_about_a_line_of_its_opening() {
        for (family, i) in shipped() {
            // "Chess Opening Theory/1. e4/1...e5/2. Nf3" is the line "e4 e5 Nf3"
            let moves: Vec<&str> = i
                .page
                .split('/')
                .skip(1)
                .map(|m| {
                    m.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.')
                        .trim()
                })
                .collect();
            let steps = book_eval::replay(&moves.join(" ")).unwrap();
            let end = steps.last().unwrap().fen.epd();
            let fits = book_eval::lines().any(|l| {
                l.family() == *family
                    && book_eval::replay(l.moves)
                        .unwrap()
                        .iter()
                        .any(|s| s.fen.epd() == end)
            });
            assert!(fits, "{family}: {}", i.page);
        }
    }
}
