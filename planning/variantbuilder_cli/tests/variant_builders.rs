//! The CLI's commands for a variant builder's file: `create`, `configure` and `build` (`VARBCLI`).

#[macro_use]
extern crate util;

use std::fs::{create_dir, read_to_string, write};
use std::path::Path;
use std::process::Output;

use assert_cmd::Command;
use indoc::indoc;
use tempfile::tempdir;

/// Runs the CLI in the folder, logging to `trace.log` in it, at debug level.
fn run(folder: &Path, args: &[&str]) -> Result<Output, anyhow::Error> {
    Ok(Command::cargo_bin("variantbuilder_cli")?
        .current_dir(folder)
        .args(["--trace", "trace.log", "-v"])
        .args(args)
        .output()?)
}

fn trace(folder: &Path) -> Result<String, anyhow::Error> {
    Ok(read_to_string(folder.join("trace.log"))?)
}

/// `VARBCLI-1`, `VARB-2`
#[test]
fn create_refuses_to_replace_a_file_without_overwrite() -> Result<(), anyhow::Error> {
    let temp_dir = tempdir()?;
    let folder = temp_dir.path();
    let file = folder.join("job1.variant.json");

    let output = run(folder, &["create", "--file", "job1.variant.json"])?;

    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let created = read_to_string(&file)?;
    assert!(created.contains("\"variant_name\": \"default\""), "{created}");
    assert_contains_inorder!(trace(folder)?, [
        "variantbuilder_app: Received event. event: Create {",
        "stores_service: Performing stores operation. operation: ReadDocument {",
        "stores_service: Performing stores operation. operation: WriteDocument {",
        "variantbuilder_app: Created variant builder. path: 'job1.variant.json'",
    ]);

    write(&file, "{}")?;
    let output = run(folder, &["create", "--file", "job1.variant.json"])?;

    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr)?;
    assert!(
        stderr.contains("Variant builder exists already. path: 'job1.variant.json'"),
        "{stderr}"
    );
    assert_eq!(read_to_string(&file)?, "{}");
    assert_contains_inorder!(trace(folder)?, [
        "variantbuilder_app: Created variant builder.",
        "variantbuilder_app: Received event. event: Create {",
        "variantbuilder_app: Event failed. error: ExistsAlready {",
    ]);

    let output = run(folder, &["create", "--file", "job1.variant.json", "--overwrite"])?;

    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(read_to_string(&file)?, created);

    Ok(())
}

/// `VARBCLI-2`, `VARB-4`, each path is relative to the variant builder's folder, as given from the folder above it, or
/// absolute if it's outside it, and only the options given are changed, an empty list or `--clear` clearing one.
#[test]
fn configure_sets_only_the_options_given() -> Result<(), anyhow::Error> {
    let temp_dir = tempdir()?;
    let folder = temp_dir.path();
    create_dir(folder.join("job1"))?;
    let file = Path::new("job1").join("job1.variant.json");
    let file = file.to_str().unwrap();
    let outside = folder.join("shared").join("parts.csv");

    run(folder, &["create", "--file", file, "--variant-name", "Variant_1"])?;
    let output = run(folder, &[
        "configure",
        "--file",
        file,
        "--eda",
        "kicad",
        "--placements",
        Path::new("job1")
            .join("placements.csv")
            .to_str()
            .unwrap(),
        "--parts",
        outside.to_str().unwrap(),
        "--global-substitutions",
        "job1/a.csv,job1/b.csv",
        "--design-substitutions",
        "job1/c.csv",
        "--ref-des-exclusion-list",
        "TP1,TP2",
        "--ref-des-no-place-list",
        "R1",
        "--bom-format",
        "jlc-pcba",
    ])?;

    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let configured: serde_json::Value = serde_json::from_str(&read_to_string(folder.join(file))?)?;
    assert_eq!(configured["variant_name"], "Variant_1");
    assert_eq!(configured["eda_tool"], "KiCad");
    assert_eq!(configured["bom_format"], "JlcPcba");
    assert_eq!(configured["placements"], "placements.csv");
    assert_eq!(configured["parts"], outside.to_str().unwrap());
    assert_eq!(
        configured["global_substitutions"],
        serde_json::json!(["a.csv", "b.csv"])
    );
    assert_eq!(configured["design_substitutions"], serde_json::json!(["c.csv"]));
    assert_eq!(configured["ref_des_exclusion_list"], serde_json::json!(["TP1", "TP2"]));
    assert_eq!(configured["ref_des_no_place_list"], serde_json::json!(["R1"]));
    assert_contains_inorder!(trace(folder)?, [
        "variantbuilder_app: Received event. event: Configure {",
        "variantbuilder_app: Configured variant builder. path: '",
        "change_count: 8",
    ]);

    let output = run(folder, &[
        "configure",
        "--file",
        file,
        "--ref-des-exclusion-list",
        "--clear",
        "eda,parts",
    ])?;

    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let configured: serde_json::Value = serde_json::from_str(&read_to_string(folder.join(file))?)?;
    assert_eq!(configured["variant_name"], "Variant_1");
    assert_eq!(configured["eda_tool"], serde_json::Value::Null);
    assert_eq!(configured["placements"], "placements.csv");
    assert_eq!(configured["parts"], serde_json::Value::Null);
    assert_eq!(configured["ref_des_exclusion_list"], serde_json::json!([]));
    // not cleared, as it always has a format.
    assert_eq!(configured["bom_format"], "JlcPcba");

    Ok(())
}

/// `VARBCLI-1`, `VARB-2`, a new variant builder is created with the options given, and its design is named after its
/// placements' file unless it's named.
#[test]
fn create_sets_the_options_given() -> Result<(), anyhow::Error> {
    let temp_dir = tempdir()?;
    let folder = temp_dir.path();

    let output = run(folder, &[
        "create",
        "--file",
        "board1_default.variant.json",
        "--eda",
        "kicad",
        "--placements",
        "board1.csv",
    ])?;

    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let created: serde_json::Value =
        serde_json::from_str(&read_to_string(folder.join("board1_default.variant.json"))?)?;
    assert_eq!(created["design_name"], "board1");
    assert_eq!(created["variant_name"], "default");
    assert_eq!(created["eda_tool"], "KiCad");
    assert_eq!(created["placements"], "board1.csv");

    Ok(())
}

/// `VARBCLI-4`, `VARB-8`
#[test]
fn create_assembly_rules_writes_a_file_with_none_and_refuses_to_replace_one() -> Result<(), anyhow::Error> {
    let temp_dir = tempdir()?;
    let folder = temp_dir.path();
    run(folder, &["create", "--file", "job1.variant.json"])?;

    let output = run(folder, &[
        "create-assembly-rules",
        "--file",
        "job1.variant.json",
        "--assembly-rules",
        "rules.csv",
    ])?;

    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(
        read_to_string(folder.join("rules.csv"))?,
        "\"RefDes\",\"Manufacturer\",\"Mpn\"\n"
    );
    let configured: serde_json::Value = serde_json::from_str(&read_to_string(folder.join("job1.variant.json"))?)?;
    assert_eq!(configured["assembly_rules"], "rules.csv");
    assert_contains_inorder!(trace(folder)?, [
        "variantbuilder_app: Received event. event: CreateAssemblyRules {",
        "variantbuilder_app: Created assembly rules. path: 'job1.variant.json', assembly_rules: 'rules.csv'",
    ]);

    write(folder.join("rules.csv"), "kept")?;
    let output = run(folder, &[
        "create-assembly-rules",
        "--file",
        "job1.variant.json",
        "--assembly-rules",
        "rules.csv",
    ])?;

    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr)?;
    assert!(
        stderr.contains("Assembly rules exist already. path: 'rules.csv'"),
        "{stderr}"
    );
    assert_eq!(read_to_string(folder.join("rules.csv"))?, "kept");

    Ok(())
}

/// `VARBCLI-2`
#[test]
fn configure_says_a_variant_builder_that_does_not_exist_is_not_found() -> Result<(), anyhow::Error> {
    let temp_dir = tempdir()?;
    let folder = temp_dir.path();

    let output = run(folder, &["configure", "--file", "job1.variant.json", "--eda", "kicad"])?;

    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr)?;
    assert!(
        stderr.contains("Variant builder not found. path: 'job1.variant.json'"),
        "{stderr}"
    );
    assert!(!folder
        .join("job1.variant.json")
        .exists());

    Ok(())
}

/// `VARBCLI-3`, `VARB-10`
///
/// Regression test for `ISSUE-28`: a placement in the variant builder's no-place list, such as a do-not-fit part,
/// isn't placed, so it shouldn't be bought or assembled, but building put it in the BOM like any other placement mapped
/// to a part, its ref-des in the item's designators and counted in its quantity, and an item whose placements were all
/// no-place was in the BOM too. The variant's placements were right, keeping it, not placed; the BOM's items were made
/// from every placement mapped to a part, without checking whether it's placed.
#[test]
fn the_bom_leaves_out_the_placements_not_placed() -> Result<(), anyhow::Error> {
    let temp_dir = tempdir()?;
    let folder = temp_dir.path();
    given_a_design_of_two_parts(folder, &["--ref-des-no-place-list", "R2,C1"])?;

    let output = run(folder, &["build", "--file", "job1.variant.json"])?;

    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(read_to_string(folder.join("job1_bom.csv"))?, indoc! {r#"
        "RefDesSet","Manufacturer","Mpn","Quantity"
        "R1","MFR1","MPN1","1"
        "#});
    let placements = read_to_string(folder.join("job1_placements.csv"))?;
    assert!(
        placements.contains("\"R2\",\"MFR1\",\"MPN1\",\"false\""),
        "{placements}"
    );
    assert!(
        placements.contains("\"C1\",\"MFR2\",\"MPN2\",\"false\""),
        "{placements}"
    );
    assert_contains_inorder!(trace(folder)?, [
        "variantbuilder_app: Received event. event: Build {",
        "stores_service: Performing stores operation. operation: WriteDocument {",
        "variantbuilder_app: Built variant. path: 'job1.variant.json'",
    ]);

    Ok(())
}

/// A DipTrace design, `board1`, of two resistors, `R1` and `R2`, of one part, `MFR1`'s `MPN1`, and a capacitor, `C1`, of
/// another, `MFR2`'s `MPN2`, and a variant builder of it, `job1.variant.json`, created with the options.
fn given_a_design_of_two_parts(folder: &Path, options: &[&str]) -> Result<(), anyhow::Error> {
    write(folder.join("board1.csv"), indoc! {r#"
        "RefDes","Name","Value","Side","X","Y","Rotation"
        "R1","RES_0402","330R","Top","10","20","90"
        "R2","RES_0402","330R","Top","30","20","90"
        "C1","CAP_0402","100nF","Top","50","20","0"
        "#})?;
    write(folder.join("parts.csv"), indoc! {r#"
        "Manufacturer","Mpn"
        "MFR1","MPN1"
        "MFR2","MPN2"
        "#})?;
    write(folder.join("part-mappings.csv"), indoc! {r#"
        "Eda","Name","Value","Manufacturer","Mpn"
        "DipTrace","RES_0402","330R","MFR1","MPN1"
        "DipTrace","CAP_0402","100nF","MFR2","MPN2"
        "#})?;

    let mut args = vec![
        "create",
        "--file",
        "job1.variant.json",
        "--eda",
        "diptrace",
        "--placements",
        "board1.csv",
        "--parts",
        "parts.csv",
        "--part-mappings",
        "part-mappings.csv",
    ];
    args.extend(options);
    let output = run(folder, &args)?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    Ok(())
}

/// Runs the CLI, checking it succeeds, and gives what it printed.
fn run_ok(folder: &Path, args: &[&str]) -> Result<String, anyhow::Error> {
    let output = run(folder, args)?;
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    Ok(String::from_utf8(output.stdout)?)
}

/// `VARBCLI-5`, `VARB-11`, `VARB-12`, `VARB-5`, an item is confirmed by its ref-des set, in any order, kept when the BOM
/// is built again, in another format too, and unconfirmed.
#[test]
fn bom_items_are_listed_confirmed_and_unconfirmed() -> Result<(), anyhow::Error> {
    let temp_dir = tempdir()?;
    let folder = temp_dir.path();
    given_a_design_of_two_parts(folder, &[])?;
    run_ok(folder, &["build", "--file", "job1.variant.json"])?;

    let list = ["bom", "--file", "job1.variant.json", "list"];
    assert_eq!(run_ok(folder, &list)?, indoc! {r#"
        "RefDesSet","Manufacturer","Mpn","Quantity","Status"
        "R1, R2","MFR1","MPN1","2","Unconfirmed"
        "C1","MFR2","MPN2","1","Unconfirmed"
        "#});

    run_ok(folder, &[
        "bom",
        "--file",
        "job1.variant.json",
        "confirm",
        "--ref-des",
        "R2, R1",
    ])?;

    assert_contains_inorder!(trace(folder)?, [
        "variantbuilder_app: Received event. event: ConfirmBomItems {",
        "variantbuilder_app: Confirmed BOM items. path: 'job1.variant.json', ref_des_sets: ['R1, R2']",
    ]);
    assert_eq!(run_ok(folder, &list)?, indoc! {r#"
        "RefDesSet","Manufacturer","Mpn","Quantity","Status"
        "R1, R2","MFR1","MPN1","2","Confirmed"
        "C1","MFR2","MPN2","1","Unconfirmed"
        "#});

    // the same items, in the JLC PCBA format, whose comment has the part.
    run_ok(folder, &[
        "configure",
        "--file",
        "job1.variant.json",
        "--bom-format",
        "jlc-pcba",
    ])?;
    run_ok(folder, &["build", "--file", "job1.variant.json"])?;

    assert_contains_inorder!(trace(folder)?, [
        "variantbuilder_app: Received event. event: Build {",
        "variantbuilder_app::variant_builders: Kept BOM confirmations. path: 'job1.variant.json', kept: 1, dropped: 0",
        "variantbuilder_app: Built variant. path: 'job1.variant.json'",
    ]);
    assert!(read_to_string(folder.join("job1_bom.csv"))?.starts_with("\"MPN1 (MFR1)\",\"R1, R2\","));
    assert_eq!(run_ok(folder, &list)?, indoc! {r#"
        "RefDesSet","Manufacturer","Mpn","Quantity","Status"
        "R1, R2","MFR1","MPN1","2","Confirmed"
        "C1","MFR2","MPN2","1","Unconfirmed"
        "#});

    run_ok(folder, &[
        "bom",
        "--file",
        "job1.variant.json",
        "unconfirm",
        "--ref-des",
        "R1, R2",
    ])?;

    assert_contains_inorder!(trace(folder)?, [
        "variantbuilder_app: Received event. event: ConfirmBomItems {",
        "variantbuilder_app: Unconfirmed BOM items. path: 'job1.variant.json', ref_des_sets: ['R1, R2']",
    ]);
    assert!(run_ok(folder, &list)?.contains("\"R1, R2\",\"MFR1\",\"MPN1\",\"2\",\"Unconfirmed\""));

    let output = run(folder, &[
        "bom",
        "--file",
        "job1.variant.json",
        "confirm",
        "--ref-des",
        "C1",
        "--ref-des",
        "C9",
    ])?;

    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr)?;
    assert!(stderr.contains("BOM item not found. ref_des_set: 'C9'"), "{stderr}");
    assert!(run_ok(folder, &list)?.contains("\"C1\",\"MFR2\",\"MPN2\",\"1\",\"Unconfirmed\""));

    Ok(())
}

/// Makes the file read-only, or writable, so a build can't write it, or can again.
fn set_readonly(path: &Path, readonly: ReadOnly) -> Result<(), anyhow::Error> {
    let mut permissions = std::fs::metadata(path)?.permissions();
    permissions.set_readonly(readonly == ReadOnly::Yes);
    std::fs::set_permissions(path, permissions)?;
    Ok(())
}

#[derive(PartialEq)]
enum ReadOnly {
    Yes,
    No,
}

/// `VARBCLI-5`, `VARB-13`, once a build fails, here as the BOM can't be written, the BOM's out of sync with the build,
/// so it isn't listed, as a tool mustn't use it, and its items aren't confirmed, until a build succeeds.
#[test]
fn a_bom_out_of_sync_with_the_build_is_not_listed_nor_confirmed() -> Result<(), anyhow::Error> {
    let temp_dir = tempdir()?;
    let folder = temp_dir.path();
    given_a_design_of_two_parts(folder, &[])?;
    run_ok(folder, &["build", "--file", "job1.variant.json"])?;
    let bom = folder.join("job1_bom.csv");
    set_readonly(&bom, ReadOnly::Yes)?;

    let output = run(folder, &["build", "--file", "job1.variant.json"])?;
    assert!(!output.status.success());

    let out_of_sync =
        "BOM out of sync with the build. path: 'job1.variant.json', build_id: 2, bom_consolidation_build_id: 1";
    let output = run(folder, &["bom", "--file", "job1.variant.json", "list"])?;
    let stderr = String::from_utf8(output.stderr)?;
    assert!(!output.status.success());
    assert!(stderr.contains(out_of_sync), "{stderr}");
    assert_eq!(String::from_utf8(output.stdout)?, "");

    let output = run(folder, &[
        "bom",
        "--file",
        "job1.variant.json",
        "confirm",
        "--ref-des",
        "C1",
    ])?;
    let stderr = String::from_utf8(output.stderr)?;
    assert!(!output.status.success());
    assert!(stderr.contains(out_of_sync), "{stderr}");

    set_readonly(&bom, ReadOnly::No)?;
    run_ok(folder, &["build", "--file", "job1.variant.json"])?;
    assert!(run_ok(folder, &["bom", "--file", "job1.variant.json", "list"])?.contains("\"C1\",\"MFR2\""));

    Ok(())
}

/// `VARBCLI-3`, `VARB-5`
#[test]
fn build_names_what_a_variant_builder_is_missing() -> Result<(), anyhow::Error> {
    let temp_dir = tempdir()?;
    let folder = temp_dir.path();
    run(folder, &["create", "--file", "job1.variant.json"])?;
    run(folder, &["configure", "--file", "job1.variant.json", "--eda", "kicad"])?;

    let output = run(folder, &["build", "--file", "job1.variant.json"])?;

    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr)?;
    assert!(
        stderr.contains(indoc! {r#"
        Variant builder incomplete. path: 'job1.variant.json', missing: ["placements", "parts", "part_mappings"]"#}),
        "{stderr}"
    );
    assert_contains_inorder!(trace(folder)?, [
        "variantbuilder_app: Received event. event: Build {",
        "stores_service: Performing stores operation. operation: ReadDocument {",
        "variantbuilder_app: Event failed. error: Incomplete {",
    ]);
    assert!(!trace(folder)?.contains("operation: ReadRecords {"));

    Ok(())
}
