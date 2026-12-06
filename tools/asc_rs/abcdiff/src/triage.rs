// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! `asc-corpus --triage`: failing items grouped by first divergence, one
//! group per agent task (DESIGN.md §6.5).

use std::collections::BTreeMap;

use crate::corpus::{Bucket, Outcome};
use crate::diff::Category;

/// The items of one bucket.
#[derive(Clone, Debug)]
pub struct Group<'a> {
    pub bucket: Bucket,
    pub items: Vec<&'a Outcome>,
}

impl Group<'_> {
    /// Who fixes it (DESIGN.md §6.5).
    pub fn owner(&self) -> &'static str {
        match self.bucket.group.as_str() {
            "unported" => "the owner of the named Java method",
            "ice" | "panic" => "the owner of the panicking code",
            "error" | "internal" => "front end, by diagnostic (L0/L1 ladder)",
            "no_reference" => "nobody: refresh the reference",
            g => Category::parse(g).map_or("?", Category::owner),
        }
    }
}

/// Every item with a bucket, grouped; the biggest groups first.
pub fn buckets(outcomes: &[Outcome]) -> Vec<Group<'_>> {
    let mut map: BTreeMap<&Bucket, Vec<&Outcome>> = BTreeMap::new();
    for o in outcomes {
        if let Some(b) = &o.bucket {
            map.entry(b).or_default().push(o);
        }
    }
    let mut groups: Vec<Group<'_>> = map
        .into_iter()
        .map(|(b, items)| Group {
            bucket: b.clone(),
            items,
        })
        .collect();
    groups.sort_by(|x, y| {
        y.items
            .len()
            .cmp(&x.items.len())
            .then_with(|| x.bucket.cmp(&y.bucket))
    });
    groups
}

/// The `--triage` listing: each group with up to `max_items` items and
/// their notes.
pub fn render_text(groups: &[Group<'_>], max_items: usize) -> String {
    let mut s = String::new();
    for g in groups {
        s.push_str(&format!(
            "== [{}] {} ({} item{}; owner {})\n",
            g.bucket.group,
            g.bucket.key,
            g.items.len(),
            if g.items.len() == 1 { "" } else { "s" },
            g.owner()
        ));
        for o in g.items.iter().take(max_items) {
            s.push_str(&format!("   {} [{}] {}\n", o.name, o.level, o.note));
        }
        if g.items.len() > max_items {
            s.push_str(&format!("   ... {} more\n", g.items.len() - max_items));
        }
    }
    s
}

/// The triage table of `CORPUS.md`.
pub fn render_markdown(groups: &[Group<'_>]) -> String {
    if groups.is_empty() {
        return "Nothing to triage.\n".into();
    }
    let mut s = String::from("| Group | Key | Items | Owner | Example |\n|---|---|---|---|---|\n");
    for g in groups {
        let cell = |t: &str| t.replace('|', "\\|");
        s.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            g.bucket.group,
            cell(&g.bucket.key),
            g.items.len(),
            g.owner(),
            g.items.first().map_or("", |o| o.name.as_str())
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::corpus::Level;

    fn outcome(name: &str, group: &str, key: &str) -> Outcome {
        Outcome {
            name: name.into(),
            level: Level::L1,
            note: String::new(),
            no_reference: None,
            bucket: Some(Bucket {
                group: group.into(),
                key: key.into(),
            }),
            report: None,
        }
    }

    #[test]
    fn groups_by_bucket_biggest_first() {
        let outcomes = [
            outcome("a", "code", "coerce_a ≠ setlocal1"),
            outcome("b", "slot_id", "slot_id"),
            outcome("c", "code", "coerce_a ≠ setlocal1"),
        ];
        let g = buckets(&outcomes);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].items.len(), 2);
        assert_eq!(g[0].owner(), "H*/I3-I4");
        assert_eq!(g[1].owner(), "D2/F*");
        let text = render_text(&g, 1);
        assert!(
            text.contains("== [code] coerce_a ≠ setlocal1 (2 items"),
            "{text}"
        );
        assert!(text.contains("... 1 more"), "{text}");
    }
}
