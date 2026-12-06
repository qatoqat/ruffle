// This file is part of asc-rs, a Rust port of the Apache Flex ActionScript
// compiler (asc 1.0, flex-sdk/modules/asc). The original is licensed to the
// Apache Software Foundation (ASF) under the Apache License, Version 2.0;
// see http://www.apache.org/licenses/LICENSE-2.0 and the flex-sdk NOTICE file.

//! The S package's acceptance (DESIGN.md §6.4): reference trait tables
//! compare equal to themselves and survive their text form, and
//! checkpoint C3 holds: the playerglobal `--dump-slots` table (FlowAnalyzer,
//! no codegen) matches the reference slot and disp ids.

use std::path::{Path, PathBuf};

use asc_abcdiff::corpus::{Item, discover};
use asc_abcdiff::slots::{SlotOutcome, SlotTable, check_item, compare, reference_table};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn items() -> Vec<Item> {
    discover(&repo())
}

#[test]
fn reference_tables_compare_equal_and_round_trip() {
    let mut n = 0;
    for item in items() {
        let Ok(abc) = &item.reference else {
            continue;
        };
        n += 1;
        let table = reference_table(abc).unwrap_or_else(|e| panic!("{}: {e}", item.name));
        assert!(
            table.objects.iter().any(|o| !o.rows.is_empty()),
            "{}: no traits",
            item.name
        );
        let report = compare(&table, &table);
        assert!(report.is_match(), "{}: {}", item.name, report.to_text(5));
        // The text form has no line for an object without traits.
        let text = table.render();
        let mut nonempty = table.clone();
        nonempty.objects.retain(|o| !o.rows.is_empty());
        assert_eq!(
            SlotTable::parse(&text).as_ref(),
            Ok(&nonempty),
            "{}: the text form does not round-trip",
            item.name
        );
    }
    assert!(n > 100, "only {n} references found");
}

/// C3 (DESIGN.md §1): the slot oracle on playerglobal.
#[test]
fn c3_playerglobal_slot_and_disp_ids_match() {
    let item = items()
        .into_iter()
        .find(|i| i.name == "playerglobal")
        .expect("the playerglobal item");
    if let Err(why) = &item.reference {
        eprintln!("skipped: playerglobal has no reference ({why})");
        return;
    }
    match check_item(&item) {
        SlotOutcome::Compared(report) => {
            assert!(report.is_match(), "{}", report.to_text(30));
            assert!(report.reference_rows > 5000, "{}", report.reference_rows);
        }
        SlotOutcome::Failed(why) => panic!("playerglobal --dump-slots failed: {why}"),
        SlotOutcome::NoReference(why) => panic!("{why}"),
    }
}

/// Every Asc test of the corpus: its slot and disp ids, read after
/// FlowAnalyzer, match its reference.
#[test]
fn asc_test_slot_and_disp_ids_match() {
    let mut problems = Vec::new();
    let mut compared = 0;
    for item in items().iter().filter(|i| i.name != "playerglobal") {
        match check_item(item) {
            SlotOutcome::Compared(report) => {
                compared += 1;
                if !report.is_match() {
                    problems.push(format!("{}: {}", item.name, report.to_text(3)));
                }
            }
            SlotOutcome::Failed(why) => problems.push(format!("{}: failed: {why}", item.name)),
            SlotOutcome::NoReference(_) => {}
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(compared > 100, "only {compared} items compared");
}
