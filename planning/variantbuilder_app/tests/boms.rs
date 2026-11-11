//! A variant builder's BOM, opened by the Variant Builder's core, each item's status worked out as it's read, and its
//! items confirmed, with no files (`VARB-11`, `VARB-12`).

mod common;

use std::path::{Path, PathBuf};

use common::{shell_with_a_design, source, Shell};
use pnp::pcb::PcbSide;
use rust_decimal_macros::dec;
use variantbuilder_app::{
    BomConfirmation, BomFormat, BomItem, BomState, EdaTool, Event, JlcPcbaBomViewItem, Part, Placement, RecordsOf,
    RefDes, RefDesSet, Revision, StandardBomViewItem, Table, TableRecords, VariantBuilderChange, VariantBuilderFile,
};

const PATH: &str = "in/job1.variant.json";

fn path() -> PathBuf {
    PathBuf::from(PATH)
}

/// Where building writes an output, in the variant builder's folder, `in`.
fn output(name: &str) -> PathBuf {
    Path::new("in").join(name)
}

fn open_bom() -> Event {
    Event::OpenBom {
        path: path(),
    }
}

fn confirm(ref_des_sets: &[&str], confirmation: BomConfirmation) -> Event {
    Event::ConfirmBomItems {
        path: path(),
        items: ref_des_sets
            .iter()
            .map(|ref_des_set| ref_des_set.parse().unwrap())
            .collect(),
        confirmation,
    }
}

fn build() -> Event {
    Event::Build {
        path: path(),
    }
}

fn item(ref_des_set: &str, manufacturer: &str, mpn: &str, quantity: usize) -> BomItem {
    BomItem {
        ref_des_set: ref_des_set.parse().unwrap(),
        manufacturer: manufacturer.to_string(),
        mpn: mpn.to_string(),
        quantity,
    }
}

/// A variant builder of the design, with its data sources relative to its folder, `in`, and the confirmations.
fn complete(confirmations: &[BomItem]) -> VariantBuilderFile {
    VariantBuilderFile {
        design_name: "design1".to_string(),
        variant_name: "Variant 1".to_string(),
        eda_tool: Some(EdaTool::DipTrace),
        placements: Some(PathBuf::from("placements.csv")),
        parts: Some(PathBuf::from("parts.csv")),
        part_mappings: Some(PathBuf::from("part-mappings.csv")),
        design_substitutions: vec![PathBuf::from("substitutions.csv")],
        bom_confirmations: confirmations.iter().cloned().collect(),
        ..VariantBuilderFile::default()
    }
}

fn given(shell: &mut Shell, file: &VariantBuilderFile) {
    shell
        .documents
        .insert(path(), file.contents().unwrap());
}

/// The file as it's written.
fn saved(shell: &Shell) -> VariantBuilderFile {
    serde_json::from_str(&shell.documents[&path()]).unwrap()
}

fn designators(item: &BomItem) -> Vec<RefDes> {
    item.ref_des_set
        .iter()
        .cloned()
        .collect()
}

/// A standard BOM of the items, at the revision.
fn standard_bom(revision: &str, items: &[BomItem]) -> TableRecords {
    TableRecords::read_only(
        Revision(revision.to_string()),
        Table::StandardBom(
            items
                .iter()
                .map(|item| StandardBomViewItem {
                    designators: designators(item),
                    part: Part::new(item.manufacturer.clone(), item.mpn.clone()),
                    quantity: item.quantity,
                })
                .collect(),
        ),
    )
}

/// A JLC PCBA BOM of the items, whose manufacturers and MPNs are only in their comments.
fn jlc_pcba_bom(items: &[BomItem]) -> TableRecords {
    TableRecords::read_only(
        Revision("bom1".to_string()),
        Table::JlcPcbaBom(
            items
                .iter()
                .map(|item| JlcPcbaBomViewItem {
                    designators: designators(item),
                    footprint: "RES_0402".to_string(),
                    jlcpcb_part: None,
                    quantity: item.quantity,
                    comment: format!("{} ({})", item.mpn, item.manufacturer),
                })
                .collect(),
        ),
    )
}

fn placement(ref_des: &str, manufacturer: &str, mpn: &str) -> Placement {
    Placement {
        ref_des: RefDes::from(ref_des),
        part: Part::new(manufacturer.to_string(), mpn.to_string()),
        place: true,
        pcb_side: PcbSide::Top,
        x: dec!(10),
        y: dec!(20),
        rotation: dec!(0),
    }
}

fn bom(shell: &Shell) -> Option<BomState> {
    shell
        .core
        .view()
        .boms
        .get(&path())
        .cloned()
}

/// Each row's ref-des set, and its status.
fn statuses(shell: &Shell) -> Vec<(String, BomConfirmation)> {
    match bom(shell) {
        Some(BomState::Loaded(view)) => view
            .rows
            .iter()
            .map(|row| (row.item.ref_des_set.to_string(), row.confirmation))
            .collect(),
        state => panic!("not loaded: {state:?}"),
    }
}

/// `VARB-11`, a ref-des set is sorted as the BOM sorts them, so it's the same set whatever order it's given in.
#[test]
fn a_ref_des_set_is_sorted_as_the_bom_sorts_them() {
    let set: RefDesSet = "R10, R2,R1 ,".parse().unwrap();

    assert_eq!(set.to_string(), "R1, R2, R10");
    assert_eq!(set, "R1, R2, R10".parse().unwrap());
}

/// `VARB-12`, `STORE-9`, a confirmation must match an item exactly, so one of another quantity doesn't confirm it.
#[test]
fn opening_a_standard_bom_reads_its_items_and_their_statuses() {
    let mut shell = Shell::default();
    given(
        &mut shell,
        &complete(&[item("R1, R2", "MFR1", "MPN1", 2), item("C1", "MFR2", "MPN2", 2)]),
    );
    let table = standard_bom("bom1", &[
        item("R1, R2", "MFR1", "MPN1", 2),
        item("C1", "MFR2", "MPN2", 1),
    ]);
    shell
        .tables
        .insert(source("job1_bom.csv"), table.clone());

    shell.process(open_bom());

    assert_eq!(shell.error(), None);
    assert_eq!(statuses(&shell), vec![
        ("R1, R2".to_string(), BomConfirmation::Confirmed),
        ("C1".to_string(), BomConfirmation::Unconfirmed),
    ]);
    let Some(BomState::Loaded(view)) = bom(&shell) else {
        panic!("not loaded")
    };
    assert_eq!(view.table, table);
    assert_eq!(view.format, BomFormat::Standard);
    assert_eq!(view.source, source("job1_bom.csv"));
    assert_eq!(view.rows[1].item, item("C1", "MFR2", "MPN2", 1));
    assert_eq!(shell.done(), vec![
        format!("read {}", path().display()),
        format!("read table Bom {{ format: Standard }} {}", source("job1_bom.csv")),
    ]);
    // building writes it, so it's read again then, not watched.
    assert_eq!(shell.watched(), Vec::<variantbuilder_app::Source>::new());
}

/// `VARB-12`, a JLC PCBA BOM's comment can't be read back reliably, so each item's part is its placements'.
#[test]
fn opening_a_jlc_pcba_bom_takes_each_items_part_from_the_variants_placements() {
    let mut shell = Shell::default();
    given(&mut shell, &VariantBuilderFile {
        bom_format: BomFormat::JlcPcba,
        ..complete(&[item("R1, R2", "MFR (1)", "MPN1", 2)])
    });
    shell.tables.insert(
        source("job1_bom.csv"),
        jlc_pcba_bom(&[item("R1, R2", "MFR (1)", "MPN1", 2)]),
    );
    shell.records.insert(
        source("job1_placements.csv"),
        RecordsOf::Placements(vec![
            placement("R1", "MFR (1)", "MPN1"),
            placement("R2", "MFR (1)", "MPN1"),
        ]),
    );

    shell.process(open_bom());

    assert_eq!(shell.error(), None);
    assert_eq!(statuses(&shell), vec![(
        "R1, R2".to_string(),
        BomConfirmation::Confirmed
    )]);
    let Some(BomState::Loaded(view)) = bom(&shell) else {
        panic!("not loaded")
    };
    assert_eq!(view.rows[0].item, item("R1, R2", "MFR (1)", "MPN1", 2));
    assert_eq!(
        shell.done()[2],
        format!("read Placements {}", source("job1_placements.csv"))
    );
}

/// `VARB-12`
#[test]
fn a_jlc_pcba_bom_that_does_not_match_the_variants_placements_is_refused() {
    let mut shell = Shell::default();
    given(&mut shell, &VariantBuilderFile {
        bom_format: BomFormat::JlcPcba,
        ..complete(&[])
    });
    shell.tables.insert(
        source("job1_bom.csv"),
        jlc_pcba_bom(&[item("R1, R2", "MFR1", "MPN1", 2)]),
    );
    shell.records.insert(
        source("job1_placements.csv"),
        RecordsOf::Placements(vec![placement("R1", "MFR1", "MPN1"), placement("R2", "MFR2", "MPN2")]),
    );

    shell.process(open_bom());

    assert_eq!(
        shell.error(),
        Some("The BOM doesn't match the variant's placements. ref_des_set: 'R1, R2'".to_string())
    );
}

/// `VARB-12`, `VARB-5`
#[test]
fn a_bom_not_built_is_not_found_and_is_read_once_it_is_built() {
    let mut shell = shell_with_a_design();
    given(&mut shell, &complete(&[]));

    shell.process(open_bom());

    assert_eq!(shell.error(), None);
    assert_eq!(
        bom(&shell),
        Some(BomState::NotFound {
            source: source("job1_bom.csv"),
        })
    );

    // the stores service would read the BOM building writes.
    shell.tables.insert(
        source("job1_bom.csv"),
        standard_bom("bom1", &[item("R1", "MFR1", "MPN1", 1)]),
    );
    shell.process(build());

    assert_eq!(shell.error(), None);
    assert_eq!(statuses(&shell), vec![("R1".to_string(), BomConfirmation::Unconfirmed)]);
}

/// `VARB-12`, `VARB-4`, configuring doesn't read the BOM, which is in the format it was built in until it's built again,
/// so the variant builder's view has the format configured, and the BOM's view the format it was read in, and a front
/// end can tell they differ.
#[test]
fn configuring_the_bom_format_does_not_read_the_bom_again() {
    let mut shell = Shell::default();
    given(&mut shell, &complete(&[]));
    shell.tables.insert(
        source("job1_bom.csv"),
        standard_bom("bom1", &[item("R1", "MFR1", "MPN1", 1)]),
    );
    shell.process(Event::Open {
        path: path(),
    });
    shell.process(open_bom());
    let done = shell.done().len();

    shell.process(Event::Configure {
        path: path(),
        changes: vec![VariantBuilderChange::BomFormat(BomFormat::JlcPcba)],
    });

    assert_eq!(shell.error(), None);
    assert!(
        !shell.done()[done..]
            .iter()
            .any(|done| done.starts_with("read table")),
        "{:?}",
        shell.done()
    );
    let view = shell.core.view();
    assert_eq!(
        view.variant_builders[&path()]
            .file
            .bom_format,
        BomFormat::JlcPcba
    );
    let Some(BomState::Loaded(bom)) = view.boms.get(&path()) else {
        panic!("not loaded")
    };
    assert_eq!(bom.format, BomFormat::Standard);
}

/// `VARB-11`, items are confirmed by their ref-des sets, in any order, kept sorted in the file, and unconfirmed.
#[test]
fn confirming_items_writes_them_to_the_file_and_updates_the_statuses() {
    let mut shell = Shell::default();
    given(&mut shell, &complete(&[]));
    shell.tables.insert(
        source("job1_bom.csv"),
        standard_bom("bom1", &[
            item("R1, R2", "MFR1", "MPN1", 2),
            item("C1", "MFR2", "MPN2", 1),
        ]),
    );
    shell.process(open_bom());

    shell.process(confirm(&["R2, R1"], BomConfirmation::Confirmed));

    assert_eq!(shell.error(), None);
    assert_eq!(
        saved(&shell)
            .bom_confirmations
            .into_iter()
            .collect::<Vec<_>>(),
        vec![item("R1, R2", "MFR1", "MPN1", 2)]
    );
    let contents = &shell.documents[&path()];
    assert!(contents.find("\"R1\"") < contents.find("\"R2\""), "{contents}");
    assert_eq!(statuses(&shell), vec![
        ("R1, R2".to_string(), BomConfirmation::Confirmed),
        ("C1".to_string(), BomConfirmation::Unconfirmed),
    ]);

    shell.process(confirm(&["C1"], BomConfirmation::Confirmed));
    shell.process(confirm(&["R1, R2"], BomConfirmation::Unconfirmed));

    assert_eq!(shell.error(), None);
    assert_eq!(
        saved(&shell)
            .bom_confirmations
            .into_iter()
            .collect::<Vec<_>>(),
        vec![item("C1", "MFR2", "MPN2", 1)]
    );
    assert_eq!(statuses(&shell), vec![
        ("R1, R2".to_string(), BomConfirmation::Unconfirmed),
        ("C1".to_string(), BomConfirmation::Confirmed),
    ]);
}

/// `VARB-11`
#[test]
fn confirming_an_item_not_in_the_bom_is_refused_and_nothing_is_written() {
    let mut shell = Shell::default();
    given(&mut shell, &complete(&[]));
    let file = shell.documents[&path()].clone();
    shell.tables.insert(
        source("job1_bom.csv"),
        standard_bom("bom1", &[item("R1", "MFR1", "MPN1", 1)]),
    );

    shell.process(confirm(&["R1", "C9"], BomConfirmation::Confirmed));

    assert_eq!(shell.error(), Some("BOM item not found. ref_des_set: 'C9'".to_string()));
    assert_eq!(shell.documents[&path()], file);
}

/// `VARB-11`
#[test]
fn confirming_items_of_a_bom_not_built_is_refused() {
    let mut shell = Shell::default();
    given(&mut shell, &complete(&[]));

    shell.process(confirm(&["R1"], BomConfirmation::Confirmed));

    assert_eq!(
        shell.error(),
        Some(format!("Data source not found. source: '{}'", source("job1_bom.csv")))
    );
}

/// `VARB-5`, `VARB-11`, a confirmation of an item that's changed, here its quantity, or gone, is dropped for good.
#[test]
fn building_keeps_only_the_confirmations_that_exactly_match_an_item_of_the_new_bom() {
    let mut shell = shell_with_a_design();
    given(
        &mut shell,
        &complete(&[
            item("R1", "MFR1", "MPN1", 1),
            item("R1, R2", "MFR1", "MPN1", 2),
            item("C1", "MFR2", "MPN2", 1),
        ]),
    );

    shell.process(build());

    assert_eq!(shell.error(), None);
    assert_eq!(
        saved(&shell)
            .bom_confirmations
            .into_iter()
            .collect::<Vec<_>>(),
        vec![item("R1", "MFR1", "MPN1", 1)]
    );
    assert_eq!(shell.done().last().unwrap(), &format!("write {}", path().display()));
}

/// `VARB-5`, `VARB-13`, the build's ID is written before the outputs, and the consolidation's, the same, after them.
#[test]
fn building_writes_the_build_id_before_the_outputs_and_the_consolidations_after() {
    let mut shell = shell_with_a_design();
    given(&mut shell, &complete(&[item("R1", "MFR1", "MPN1", 1)]));

    shell.process(build());

    assert_eq!(shell.error(), None);
    let writes: Vec<String> = shell
        .done()
        .into_iter()
        .filter(|done| done.starts_with("write"))
        .collect();
    assert_eq!(writes, vec![
        format!("write {}", path().display()),
        format!("write {}", output("job1_placements.csv").display()),
        format!("write {}", output("job1_bom.csv").display()),
        format!("write {}", path().display()),
    ]);
    let file = saved(&shell);
    assert_eq!((file.build_id, file.bom_consolidation_build_id), (1, 1));
    assert_eq!(file.bom_confirmations.len(), 1);
}

/// `VARB-13`, a build that fails, here as the BOM can't be written, keeps the confirmations, and the BOM's view is out
/// of sync with the build, the core knowing it from the file it wrote, reading nothing, and confirming is refused, until
/// a build succeeds.
#[test]
fn a_build_that_fails_keeps_the_confirmations_and_the_bom_is_out_of_sync() {
    let mut shell = shell_with_a_design();
    given(&mut shell, &complete(&[item("R1", "MFR1", "MPN1", 1)]));
    shell.tables.insert(
        source("job1_bom.csv"),
        standard_bom("bom1", &[item("R1", "MFR1", "MPN1", 1)]),
    );
    shell.process(open_bom());
    assert_eq!(statuses(&shell), vec![("R1".to_string(), BomConfirmation::Confirmed)]);
    shell
        .refused
        .insert(output("job1_bom.csv"), "Disk full.".to_string());
    let done = shell.done().len();

    shell.process(build());

    assert_eq!(shell.error(), Some("Disk full.".to_string()));
    let file = saved(&shell);
    assert_eq!((file.build_id, file.bom_consolidation_build_id), (1, 0));
    assert_eq!(file.bom_confirmations.len(), 1);
    assert_eq!(
        bom(&shell),
        Some(BomState::OutOfSync {
            source: source("job1_bom.csv"),
            build_id: 1,
            bom_consolidation_build_id: 0,
        })
    );
    assert!(
        !shell.done()[done..]
            .iter()
            .any(|done| done.starts_with("read table")),
        "{:?}",
        shell.done()
    );

    let contents = shell.documents[&path()].clone();
    shell.process(confirm(&["R1"], BomConfirmation::Unconfirmed));
    assert_eq!(
        shell.error(),
        Some(format!(
            "BOM out of sync with the build. path: '{}', build_id: 1, bom_consolidation_build_id: 0",
            path().display()
        ))
    );
    assert_eq!(shell.documents[&path()], contents);

    shell.refused.clear();
    shell.process(build());

    assert_eq!(shell.error(), None);
    let file = saved(&shell);
    assert_eq!((file.build_id, file.bom_consolidation_build_id), (2, 2));
    assert_eq!(statuses(&shell), vec![("R1".to_string(), BomConfirmation::Confirmed)]);
}

/// `VARB-12`, `VARB-13`, a BOM out of sync with the build may be partial, so only the file's read, not the BOM.
#[test]
fn opening_a_bom_out_of_sync_with_the_build_reads_only_the_file() {
    let mut shell = Shell::default();
    given(&mut shell, &VariantBuilderFile {
        build_id: 2,
        bom_consolidation_build_id: 1,
        ..complete(&[])
    });
    shell.tables.insert(
        source("job1_bom.csv"),
        standard_bom("bom1", &[item("R1", "MFR1", "MPN1", 1)]),
    );

    shell.process(open_bom());

    assert_eq!(shell.error(), None);
    assert_eq!(
        bom(&shell),
        Some(BomState::OutOfSync {
            source: source("job1_bom.csv"),
            build_id: 2,
            bom_consolidation_build_id: 1,
        })
    );
    assert_eq!(shell.done(), vec![format!("read {}", path().display())]);
}
