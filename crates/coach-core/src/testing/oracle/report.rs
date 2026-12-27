//! One check's result and how a run of checks is written down.

/// What one check found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Check {
    /// A short stable name, for example `exchange`.
    pub id: &'static str,
    /// What was compared, in words a non-player can follow.
    pub title: String,
    /// The pass bar in words; empty for a number that is only reported.
    pub bar: String,
    /// The smallest share (0 to 1) that passes; `None` for a number that is only reported.
    pub needed: Option<f64>,
    pub total: usize,
    pub passed: usize,
    /// Cases left out, by reason.
    pub excluded: Vec<(String, usize)>,
    /// Facts worth reading next to the result.
    pub notes: Vec<String>,
    /// Every miss, one line each.
    pub misses: Vec<String>,
}

impl Check {
    pub fn new(id: &'static str, title: &str, bar: &str, needed: Option<f64>) -> Check {
        Check {
            id,
            title: title.to_owned(),
            bar: bar.to_owned(),
            needed,
            ..Check::default()
        }
    }

    /// Counts one compared case; `miss` is written only when it failed.
    pub fn count(&mut self, ok: bool, miss: impl FnOnce() -> String) {
        self.total += 1;
        if ok {
            self.passed += 1;
        } else {
            self.misses.push(miss());
        }
    }

    /// Counts one case left out of the comparison.
    pub fn skip(&mut self, reason: &str) {
        match self.excluded.iter_mut().find(|(r, _)| r == reason) {
            Some((_, n)) => *n += 1,
            None => self.excluded.push((reason.to_owned(), 1)),
        }
    }

    /// The share that passed, 0 when nothing was compared.
    pub fn share(&self) -> f64 {
        if self.total == 0 {
            0.0
        } else {
            self.passed as f64 / self.total as f64
        }
    }

    /// True when the bar is met. A check with a bar and nothing compared has not met it.
    pub fn met(&self) -> bool {
        self.needed
            .is_none_or(|needed| self.total > 0 && self.share() + 1e-12 >= needed)
    }

    /// "994 of 1000 (99.4%)".
    pub fn result(&self) -> String {
        format!(
            "{} of {} ({:.1}%)",
            self.passed,
            self.total,
            self.share() * 100.0
        )
    }

    /// The result and the first misses, for a test failure message.
    pub fn summary(&self) -> String {
        let mut text = format!("{}: {}", self.id, self.result());
        for miss in self.misses.iter().take(20) {
            text.push_str("\n  ");
            text.push_str(miss);
        }
        text
    }
}

/// The whole report: a table of every check with its bar and result, then each check's facts and
/// every miss. `intro` is written above the table.
pub fn markdown(intro: &str, checks: &[Check]) -> String {
    let mut out = String::from("# Chess correctness report\n\n");
    out.push_str(intro.trim_end());
    out.push_str(
        "\n\n## Results\n\n| Check | Bar | Result | Verdict |\n| --- | --- | --- | --- |\n",
    );
    for c in checks {
        let verdict = match (c.needed, c.met()) {
            (None, _) => "reported",
            (Some(_), true) => "met",
            (Some(_), false) => "**MISSED**",
        };
        let bar = if c.bar.is_empty() { "none" } else { &c.bar };
        out.push_str(&format!(
            "| `{}`: {} | {bar} | {} | {verdict} |\n",
            c.id,
            c.title,
            c.result()
        ));
    }
    for c in checks {
        out.push_str(&format!("\n## `{}`\n\n{}.\n", c.id, c.title));
        for note in &c.notes {
            out.push_str(&format!("\n- {note}"));
        }
        for (reason, n) in &c.excluded {
            out.push_str(&format!("\n- left out, {reason}: {n}"));
        }
        if !c.notes.is_empty() || !c.excluded.is_empty() {
            out.push('\n');
        }
        if c.misses.is_empty() {
            out.push_str("\nNo misses.\n");
            continue;
        }
        out.push_str(&format!(
            "\n<details><summary>Misses: {}</summary>\n\n",
            c.misses.len()
        ));
        for miss in &c.misses {
            out.push_str(&format!("- {miss}\n"));
        }
        out.push_str("\n</details>\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s10al_24_the_report_lists_every_bar_result_and_miss() {
        let mut passed = Check::new("a", "First", "100%", Some(1.0));
        passed.count(true, String::new);
        let mut missed = Check::new("b", "Second", "100%", Some(1.0));
        missed.count(false, || "position x: app 1, reference 2".to_owned());
        missed.notes.push("a fact".to_owned());
        missed.skip("in check");
        let reported = Check::new("c", "Third", "", None);
        let text = markdown("Intro.", &[passed, missed, reported]);
        for part in [
            "| `a`: First | 100% | 1 of 1 (100.0%) | met |",
            "| `b`: Second | 100% | 0 of 1 (0.0%) | **MISSED** |",
            "| `c`: Third | none | 0 of 0 (0.0%) | reported |",
            "- position x: app 1, reference 2",
            "- a fact",
            "- left out, in check: 1",
            "No misses.",
        ] {
            assert!(text.contains(part), "{part}\n{text}");
        }
    }

    #[test]
    fn s10al_4_a_check_meets_its_bar_only_with_enough_passes_and_something_compared() {
        let mut c = Check::new("x", "X", "97%", Some(0.97));
        assert!(!c.met(), "nothing compared is not a pass");
        for i in 0..100 {
            c.count(i >= 3, || format!("case {i}"));
        }
        assert!(c.met());
        c.count(false, || "one more".to_owned());
        assert!(!c.met());
        assert_eq!(c.misses.len(), 4);
        assert_eq!(c.result(), "97 of 101 (96.0%)");
        c.skip("in check");
        c.skip("in check");
        assert_eq!(c.excluded, vec![("in check".to_owned(), 2)]);
        assert!(
            Check::new("y", "Y", "", None).met(),
            "a reported number has no bar"
        );
    }
}
