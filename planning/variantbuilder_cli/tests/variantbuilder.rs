#[macro_use]
extern crate util;

#[cfg(test)]
mod tests {
    use std::fs::read_to_string;
    use std::path::PathBuf;
    use std::process::Command;

    use assert_cmd::prelude::OutputAssertExt;
    use csv::QuoteStyle;
    use indoc::indoc;
    use predicates::prelude::*;
    use predicates_tree::CaseTreeExt;
    use rust_decimal::Decimal;
    use rust_decimal_macros::dec;
    use stores::part_mappings::test::TestPartMappingRecord;
    use stores::test::load_out_builder::TestLoadOutRecord;
    use tempfile::{tempdir, TempDir};
    use util::test::{build_temp_csv_file, build_temp_file, dump_args, dump_file, prepare_args, print};

    /// This functional test tests the following:
    ///
    /// * cli argument parsing
    /// * placement file parsing (diptrace)
    /// * global and assembly substitution file parsing and application order of substitutions
    /// * load-out file parsing and matching of placements to load-out
    /// * parts file parsing
    /// * parts mappings file parsing
    /// * assembly rules file parsing
    /// * placement to parts using substitutions, loadouts, and rules.
    /// * human-readable output generation, including mapping tree
    /// * normalized placements file generation, suitable for use with the `planner` app.
    ///
    /// Note: it was written before the migration to crux, arguably some of this test could be moved
    /// into the `variantbuilder_app` crate, leaving behind only the CLI specific tests; but then
    /// there would not be a full functional test of the CLI + Crux APP integration...
    ///
    /// There are tests for other EDA tools which are similar, but they are essentially cut-down
    /// versions of this test, focussing only on the EDA tool differences.
    #[test]
    fn build() -> Result<(), std::io::Error> {
        // given
        let temp_dir = tempdir()?;

        // and placements
        let (test_placements_path, test_placements_file_name) = build_temp_csv_file(&temp_dir, "placements");

        let mut writer = csv::WriterBuilder::new()
            .quote_style(QuoteStyle::Always)
            .from_path(test_placements_path.clone())?;

        writer.serialize(TestDiptracePlacementRecord {
            ref_des: "R1".to_string(),
            name: "RES_0402".to_string(),
            value: "330R".to_string(),
            side: "Top".to_string(),
            x: Decimal::from(10),
            y: Decimal::from(110),
            rotation: Decimal::from(0),
        })?;
        writer.serialize(TestDiptracePlacementRecord {
            ref_des: "R2".to_string(),
            name: "RES_0402".to_string(),
            value: "330R 1/16W 5%".to_string(),
            side: "Top".to_string(),
            x: Decimal::from(20),
            y: Decimal::from(120),
            rotation: Decimal::from(90),
        })?;
        writer.serialize(TestDiptracePlacementRecord {
            ref_des: "R3".to_string(),
            name: "RES_0402".to_string(),
            value: "470R 1/16W 5%".to_string(),
            side: "Top".to_string(),
            x: Decimal::from(30),
            y: Decimal::from(130),
            rotation: Decimal::from(180),
        })?;
        writer.serialize(TestDiptracePlacementRecord {
            ref_des: "R4".to_string(),
            name: "RES_0402".to_string(),
            value: "220R 1/16W 5%".to_string(),
            side: "Top".to_string(),
            x: Decimal::from(40),
            y: Decimal::from(140),
            rotation: Decimal::from(270),
        })?;
        writer.serialize(TestDiptracePlacementRecord {
            ref_des: "D1".to_string(),
            name: "DIO_0603".to_string(),
            value: "1A 10V".to_string(),
            side: "Top".to_string(),
            x: Decimal::from(50),
            y: Decimal::from(150),
            rotation: Decimal::from(45),
        })?;
        writer.serialize(TestDiptracePlacementRecord {
            ref_des: "C1".to_string(),
            name: "CAP_0402".to_string(),
            value: "10uF 6.3V 20%".to_string(),
            side: "Top".to_string(),
            x: Decimal::from(60),
            y: Decimal::from(160),
            rotation: Decimal::from(135),
        })?;
        writer.serialize(TestDiptracePlacementRecord {
            ref_des: "J1".to_string(),
            name: "HEADER_2P".to_string(),
            value: "POWER".to_string(),
            side: "Top".to_string(),
            x: Decimal::from(70),
            y: Decimal::from(170),
            rotation: Decimal::from(225),
        })?;
        writer.serialize(TestDiptracePlacementRecord {
            ref_des: "TP1".to_string(),
            name: "".to_string(),
            value: "".to_string(),
            side: "Top".to_string(),
            x: Decimal::from(80),
            y: Decimal::from(180),
            rotation: Decimal::from(315),
        })?;
        writer.serialize(TestDiptracePlacementRecord {
            ref_des: "TP2".to_string(),
            name: "".to_string(),
            value: "".to_string(),
            side: "Top".to_string(),
            x: Decimal::from(90),
            y: Decimal::from(190),
            rotation: Decimal::from(5),
        })?;

        writer.flush()?;

        dump_file("placements", test_placements_path.clone())?;

        let placements_arg = format!(
            "--placements {}",
            test_placements_file_name
                .to_str()
                .unwrap()
        );

        // and per-assembly-variant substitutions
        let (test_assembly_substitutions_path, test_assembly_substitutions_file_name) =
            build_temp_csv_file(&temp_dir, "assembly-substitutions");

        let mut writer = csv::WriterBuilder::new()
            .quote_style(QuoteStyle::Always)
            .from_path(test_assembly_substitutions_path.clone())?;

        writer.serialize(TestDiptraceSubstitutionRecord {
            eda: "DipTrace".to_string(),
            name_pattern: "RES_0402".to_string(),
            value_pattern: "330R".to_string(),
            name: "RES_0402".to_string(),
            value: "330R 1/16W 5%".to_string(),
            comment: Some("Use 5% 1/16W by default".to_string()),
        })?;

        writer.flush()?;

        dump_file("assembly substitutions", test_assembly_substitutions_path.clone())?;

        // and global substitutions
        let (test_global_substitutions_path, test_global_substitutions_file_name) =
            build_temp_csv_file(&temp_dir, "global-substitutions");

        let mut writer = csv::WriterBuilder::new()
            .quote_style(QuoteStyle::Always)
            .from_path(test_global_substitutions_path.clone())?;

        writer.serialize(TestDiptraceSubstitutionRecord {
            eda: "DipTrace".to_string(),
            name_pattern: "HEADER_2P".to_string(),
            value_pattern: "BLACK".to_string(),
            name: "CONN_HEADER_2P54_2P_NS_V".to_string(),
            value: "BLACK".to_string(),
            comment: Some("Use a more specific header".to_string()),
        })?;
        writer.serialize(TestDiptraceSubstitutionRecord {
            eda: "DipTrace".to_string(),
            name_pattern: "HEADER_2P".to_string(),
            value_pattern: "POWER".to_string(),
            name: "HEADER_2P".to_string(),
            value: "BLACK".to_string(),
            comment: Some("!Use the black 2P headers instead".to_string()),
        })?;

        writer.flush()?;

        dump_file("global substitutions", test_placements_path.clone())?;

        let substitutions_arg = format!(
            "--design-substitutions {} --global-substitutions {}",
            test_assembly_substitutions_file_name
                .to_str()
                .unwrap(),
            test_global_substitutions_file_name
                .to_str()
                .unwrap(),
        );

        // and load-out
        let (test_load_out_path, test_load_out_file_name) = build_temp_csv_file(&temp_dir, "load_out");

        let mut writer = csv::WriterBuilder::new()
            .quote_style(QuoteStyle::Always)
            .from_path(test_load_out_path.clone())?;

        writer.serialize(TestLoadOutRecord {
            reference: "FEEDER_1".to_string(),
            manufacturer: "RES_MFR2".to_string(),
            mpn: "RES2".to_string(),
        })?;

        // and two resistors which can both be used by the same placement
        writer.serialize(TestLoadOutRecord {
            reference: "FEEDER_2".to_string(),
            manufacturer: "RES_MFR3".to_string(),
            mpn: "RES3".to_string(),
        })?;
        writer.serialize(TestLoadOutRecord {
            reference: "FEEDER_3".to_string(),
            manufacturer: "RES_MFR4".to_string(),
            mpn: "RES4".to_string(),
        })?;

        writer.flush()?;

        dump_file("load-out", test_load_out_path.clone())?;

        let load_out_arg = format!(
            "--load-out {}",
            test_load_out_file_name
                .to_str()
                .unwrap()
        );

        // and parts
        let (test_parts_path, test_parts_file_name) = build_temp_csv_file(&temp_dir, "parts");

        let mut writer = csv::WriterBuilder::new()
            .quote_style(QuoteStyle::Always)
            .from_path(test_parts_path.clone())?;

        writer.serialize(TestPartRecord {
            manufacturer: "CONN_MFR1".to_string(),
            mpn: "CONN1".to_string(),
        })?;
        writer.serialize(TestPartRecord {
            manufacturer: "RES_MFR1".to_string(),
            mpn: "RES1".to_string(),
        })?;
        writer.serialize(TestPartRecord {
            manufacturer: "RES_MFR2".to_string(),
            mpn: "RES2".to_string(),
        })?;
        writer.serialize(TestPartRecord {
            manufacturer: "RES_MFR3".to_string(),
            mpn: "RES3".to_string(),
        })?;
        writer.serialize(TestPartRecord {
            manufacturer: "RES_MFR4".to_string(),
            mpn: "RES4".to_string(),
        })?;
        writer.serialize(TestPartRecord {
            manufacturer: "RES_MFR5".to_string(),
            mpn: "RES5".to_string(),
        })?;
        writer.serialize(TestPartRecord {
            manufacturer: "RES_MFR6".to_string(),
            mpn: "RES6".to_string(),
        })?;
        writer.serialize(TestPartRecord {
            manufacturer: "DIO_MFR1".to_string(),
            mpn: "DIO1".to_string(),
        })?;
        writer.serialize(TestPartRecord {
            manufacturer: "DIO_MFR2".to_string(),
            mpn: "DIO2".to_string(),
        })?;

        writer.flush()?;

        dump_file("parts", test_parts_path.clone())?;

        let parts_arg = format!("--parts {}", test_parts_file_name.to_str().unwrap());

        // and part mappings
        let (test_part_mappings_path, test_part_mappings_file_name) = build_temp_csv_file(&temp_dir, "part_mappings");

        let mut writer = csv::WriterBuilder::new()
            .quote_style(QuoteStyle::Always)
            .from_path(test_part_mappings_path.clone())?;

        // and a mapping for a resistor
        writer.serialize(TestPartMappingRecord {
            name: Some("RES_0402".to_string()),
            value: Some("330R 1/16W 5%".to_string()),
            // maps to
            manufacturer: "RES_MFR1".to_string(),
            mpn: "RES1".to_string(),
            ..TestPartMappingRecord::diptrace_defaults()
        })?;
        // and an alternative mapping for the same resistor
        // Note: having two potential mappings forces the system (or user) to select one
        writer.serialize(TestPartMappingRecord {
            name: Some("RES_0402".to_string()),
            value: Some("330R 1/16W 5%".to_string()),
            // maps to
            manufacturer: "RES_MFR2".to_string(),
            mpn: "RES2".to_string(),
            ..TestPartMappingRecord::diptrace_defaults()
        })?;

        // and two more mappings for a different resistor
        writer.serialize(TestPartMappingRecord {
            name: Some("RES_0402".to_string()),
            value: Some("470R 1/16W 5%".to_string()),
            // maps to
            manufacturer: "RES_MFR3".to_string(),
            mpn: "RES3".to_string(),
            ..TestPartMappingRecord::diptrace_defaults()
        })?;
        writer.serialize(TestPartMappingRecord {
            name: Some("RES_0402".to_string()),
            value: Some("470R 1/16W 5%".to_string()),
            // maps to
            manufacturer: "RES_MFR4".to_string(),
            mpn: "RES4".to_string(),
            ..TestPartMappingRecord::diptrace_defaults()
        })?;

        // and two more mappings for another different resistor
        writer.serialize(TestPartMappingRecord {
            name: Some("RES_0402".to_string()),
            value: Some("220R 1/16W 5%".to_string()),
            // maps to
            manufacturer: "RES_MFR5".to_string(),
            mpn: "RES5".to_string(),
            ..TestPartMappingRecord::diptrace_defaults()
        })?;
        writer.serialize(TestPartMappingRecord {
            name: Some("RES_0402".to_string()),
            value: Some("220R 1/16W 5%".to_string()),
            // maps to
            manufacturer: "RES_MFR6".to_string(),
            mpn: "RES6".to_string(),
            ..TestPartMappingRecord::diptrace_defaults()
        })?;
        // and two more mappings for a diode
        writer.serialize(TestPartMappingRecord {
            name: Some("DIO_0603".to_string()),
            value: Some("1A 10V".to_string()),
            // maps to
            manufacturer: "DIO_MFR1".to_string(),
            mpn: "DIO1".to_string(),
            ..TestPartMappingRecord::diptrace_defaults()
        })?;
        writer.serialize(TestPartMappingRecord {
            name: Some("DIO_0603".to_string()),
            value: Some("1A 10V".to_string()),
            // maps to
            manufacturer: "DIO_MFR2".to_string(),
            mpn: "DIO2".to_string(),
            ..TestPartMappingRecord::diptrace_defaults()
        })?;
        // and a single mapping for the connector
        writer.serialize(TestPartMappingRecord {
            name: Some("CONN_HEADER_2P54_2P_NS_V".to_string()),
            value: Some("BLACK".to_string()),
            // maps to
            manufacturer: "CONN_MFR1".to_string(),
            mpn: "CONN1".to_string(),
            ..TestPartMappingRecord::diptrace_defaults()
        })?;

        writer.flush()?;

        dump_file("part mappings", test_part_mappings_path.clone())?;

        let part_mappings_arg = format!(
            "--part-mappings {}",
            test_part_mappings_file_name
                .to_str()
                .unwrap()
        );

        // and assembly-rules
        let (test_assembly_rule_path, test_assembly_rule_file_name) = build_temp_csv_file(&temp_dir, "assembly_rule");

        let mut writer = csv::WriterBuilder::new()
            .quote_style(QuoteStyle::Always)
            .from_path(test_assembly_rule_path.clone())?;

        writer.serialize(TestAssemblyRuleRecord {
            ref_des: "D1".to_string(),
            manufacturer: "DIO_MFR2".to_string(),
            mpn: "DIO2".to_string(),
        })?;

        writer.flush()?;

        dump_file("assembly rules", test_assembly_rule_path.clone())?;

        let assembly_rules_arg = format!(
            "--assembly-rules {}",
            test_assembly_rule_file_name
                .to_str()
                .unwrap()
        );

        // and
        let expected_part_mapping_tree = indoc! {"
            Mapping Result
            ├── R1 (name: 'RES_0402', value: '330R')
            │   └── Substituted (name: 'RES_0402', value: '330R 1/16W 5%'), by (name_pattern: 'RES_0402', value_pattern: '330R'), comment: 'Use 5% 1/16W by default'
            │       ├── manufacturer: 'RES_MFR1', mpn: 'RES1'
            │       └── manufacturer: 'RES_MFR2', mpn: 'RES2' (Found in load-out, reference: 'FEEDER_1')
            ├── R3 (name: 'RES_0402', value: '470R 1/16W 5%')
            │   ├── manufacturer: 'RES_MFR3', mpn: 'RES3' (Found in load-out, reference: 'FEEDER_2')
            │   ├── manufacturer: 'RES_MFR4', mpn: 'RES4' (Found in load-out, reference: 'FEEDER_3')
            │   └── ERROR: Unresolved mapping - Conflicting rules.
            ├── R4 (name: 'RES_0402', value: '220R 1/16W 5%')
            │   ├── manufacturer: 'RES_MFR5', mpn: 'RES5'
            │   ├── manufacturer: 'RES_MFR6', mpn: 'RES6'
            │   └── ERROR: Unresolved mapping - No rules applied.
            ├── D1 (name: 'DIO_0603', value: '1A 10V')
            │   ├── manufacturer: 'DIO_MFR1', mpn: 'DIO1'
            │   └── manufacturer: 'DIO_MFR2', mpn: 'DIO2' (Matched assembly-rule)
            ├── C1 (name: 'CAP_0402', value: '10uF 6.3V 20%')
            │   └── ERROR: Unresolved mapping - No mappings found.
            ├── J1 (name: 'HEADER_2P', value: 'POWER')
            │   └── Substituted (name: 'HEADER_2P', value: 'BLACK'), by (name_pattern: 'HEADER_2P', value_pattern: 'POWER'), warning: 'Use the black 2P headers instead'
            │       └── Substituted (name: 'CONN_HEADER_2P54_2P_NS_V', value: 'BLACK'), by (name_pattern: 'HEADER_2P', value_pattern: 'BLACK'), comment: 'Use a more specific header'
            │           └── manufacturer: 'CONN_MFR1', mpn: 'CONN1' (Auto-selected)
            ├── TP1 (name: '', value: '')
            │   └── ERROR: Unresolved mapping - No mappings found.
            └── TP2 (name: '', value: '')
                └── ERROR: Unresolved mapping - No mappings found.
        "};

        // and
        let expected_csv_content = indoc! {r#"
            "RefDes","Manufacturer","Mpn","Place","PcbSide","X","Y","Rotation"
            "R1","RES_MFR2","RES2","true","Top","10","110","0"
            "R3","","","true","Top","30","130","180"
            "R4","","","true","Top","40","140","-90"
            "D1","DIO_MFR2","DIO2","true","Top","50","150","45"
            "C1","","","true","Top","60","160","135"
            "J1","CONN_MFR1","CONN1","true","Top","70","170","-135"
            "TP1","","","false","Top","80","180","-45"
            "TP2","","","false","Top","90","190","5"
        "#}
        .to_string();

        let (test_csv_output_path, test_csv_output_file_name) = build_temp_csv_file(&temp_dir, "output");
        let csv_output_arg = format!(
            "--output {}",
            test_csv_output_file_name
                .to_str()
                .unwrap()
        );

        // and
        let (test_trace_log_path, test_trace_log_file_name) = build_temp_file(&temp_dir, "trace", "log");
        let trace_log_arg = format!(
            "--trace {}",
            test_trace_log_file_name
                .to_str()
                .unwrap()
        );

        // when
        create_configure_and_build(&temp_dir, &trace_log_arg, vec!["--variant-name", "Variant_1"], vec![
            "--eda diptrace",
            placements_arg.as_str(),
            parts_arg.as_str(),
            part_mappings_arg.as_str(),
            load_out_arg.as_str(),
            substitutions_arg.as_str(),
            assembly_rules_arg.as_str(),
            csv_output_arg.as_str(),
            "--ref-des-list R1,R3,R4,D1,C1,J1,TP1,TP2",
            "--ref-des-no-place-list TP1,TP2",
            // `VARBCLI-2`, `VARB-10`
            "--bom-format jlc-pcba",
        ]);

        // and
        let trace_content: String = read_to_string(test_trace_log_path.clone())?;
        println!("{}", trace_content);

        // and
        let expected_substitutions_file_1_message = format!(
            "Loaded 1 substitution rules from {}\n",
            test_assembly_substitutions_file_name
                .to_str()
                .unwrap()
        );
        let expected_substitutions_file_2_message = format!(
            "Loaded 2 substitution rules from {}\n",
            test_global_substitutions_file_name
                .to_str()
                .unwrap()
        );

        // `VARB-6`, `VARBCLI-1` to `VARBCLI-3`
        assert_contains_inorder!(trace_content, [
            "variantbuilder_app: Received event. event: Create {",
            "variantbuilder_app: Created variant builder. path: '",
            "variantbuilder_app: Received event. event: Configure {",
            "variantbuilder_app: Configured variant builder. path: '",
            "change_count: 12",
            "variantbuilder_app: Received event. event: Build {",
            "variantbuilder_app::variant_builders: Building variant. path: '",
            "Loaded 9 placements\n",
            expected_substitutions_file_1_message.as_str(),
            expected_substitutions_file_2_message.as_str(),
            "Loaded 9 parts\n",
            "Loaded 9 part mappings\n",
            "Loaded 3 load-out items\n",
            "Loaded 1 assembly rules\n",
            "Assembly variant: Variant_1\n",
            "Ref_des list: R1, R3, R4, D1, C1, J1, TP1, TP2\n",
            "Matched 8 placements for assembly variant\n",
            expected_part_mapping_tree,
            "5 Mapping failure(s)\n",
            "variantbuilder_app: Built variant. path: '",
        ]);
        assert!(!trace_content.contains("Event failed."));

        // and
        let csv_output_file = assert_fs::NamedTempFile::new(test_csv_output_path).unwrap();
        let csv_content = read_to_string(csv_output_file)?;
        println!("{}", csv_content);

        assert_csv_content(csv_content, expected_csv_content);

        // `VARB-10`, in JLC PCBA's format, without headers, the parts in order, CONN_MFR1's first, the comment first.
        let bom_content = read_to_string(temp_dir.path().join("job1_bom.csv"))?;
        println!("{}", bom_content);
        assert!(
            bom_content.starts_with("\"CONN1 (CONN_MFR1)\",\"J1\",\""),
            "{bom_content}"
        );

        Ok(())
    }

    /// The variant builder's file the tests build from, in the folder.
    pub fn variant_builder_file(temp_dir: &TempDir) -> PathBuf {
        temp_dir
            .path()
            .join("job1.variant.json")
    }

    /// Runs the CLI with the arguments, after `--trace` and `-v`, and checks it succeeds.
    pub fn run(trace_log_arg: &str, args: Vec<&str>) {
        let args = prepare_args([vec![trace_log_arg, "-v"], args].concat());
        dump_args(&args);

        Command::new(env!("CARGO_BIN_EXE_variantbuilder_cli"))
            .args(args)
            .assert()
            .stderr(print("stderr"))
            .stdout(print("stdout"))
            .success();
    }

    /// Creates a variant builder in the folder with the create arguments, configures it with the configure arguments,
    /// and builds it (`VARBCLI-1` to `VARBCLI-3`).
    fn create_configure_and_build(
        temp_dir: &TempDir,
        trace_log_arg: &str,
        create_args: Vec<&str>,
        configure_args: Vec<&str>,
    ) {
        let file = variant_builder_file(temp_dir);
        let file = file.to_str().unwrap();
        run(trace_log_arg, [vec!["create", "--file", file], create_args].concat());
        run(
            trace_log_arg,
            [vec!["configure", "--file", file], configure_args].concat(),
        );
        run(trace_log_arg, vec!["build", "--file", file]);
    }

    fn assert_csv_content(csv_content: String, expected_csv_content: String) {
        if let Some(case) = predicate::str::diff(expected_csv_content).find_case(false, csv_content.as_str()) {
            panic!("Unexpected CSV content\n{}", case.tree());
        }
    }

    /// See `build` test, this test is focussed on Kicad specifics
    #[test]
    fn build_kicad_using_default_assembly_variant() -> Result<(), std::io::Error> {
        // and
        let temp_dir = tempdir()?;

        // FIXME KiCad isn't consistent with it's creation of CSV files. The header row doesn't contain quotes but the rows
        //       that contain data do, for example (KiCad 9.0.1):
        //       ```
        //       Ref,Val,Package,PosX,PosY,Rot,Side
        //       "D1","RED","LED_0402_1005Metric",152.485000,-93.000000,0.000000,top
        //       ```
        //       Since this test is using a CSV generator to write the test records the CSV file will not be the same
        //       as what KiCad generates.
        //       Until this is fixed in both a) the test, and b) the production code, users will need to add quotes manually.

        // and placements
        let (test_placements_path, test_placements_file_name) = build_temp_csv_file(&temp_dir, "placements-all-pos");

        let mut writer = csv::WriterBuilder::new()
            .quote_style(QuoteStyle::Always)
            .from_path(test_placements_path.clone())?;

        writer.serialize(TestKiCadPlacementRecord {
            ref_des: "R1".to_string(),
            package: "R_0402_1005Metric".to_string(),
            val: "330R".to_string(),
            side: "top".to_string(),
            x: Decimal::from(10),
            y: Decimal::from(110),
            rotation: dec!(-179.999),
        })?;

        writer.flush()?;

        dump_file("placements", test_placements_path.clone())?;

        let placements_arg = format!(
            "--placements {}",
            test_placements_file_name
                .to_str()
                .unwrap()
        );

        // and global substitutions
        let (test_global_substitutions_path, test_global_substitutions_file_name) =
            build_temp_csv_file(&temp_dir, "global-substitutions");

        let mut writer = csv::WriterBuilder::new()
            .quote_style(QuoteStyle::Always)
            .from_path(test_global_substitutions_path.clone())?;

        writer.serialize(TestKiCadSubstitutionRecord {
            eda: "KiCad".to_string(),
            package_pattern: "R_0402_1005Metric".to_string(),
            val_pattern: "330R".to_string(),
            package: "R_0402_1005Metric".to_string(),
            val: "330R 1/16W 5%".to_string(),
        })?;

        writer.flush()?;

        dump_file("global substitutions", test_placements_path.clone())?;

        let substitutions_arg = format!(
            "--global-substitutions {}",
            test_global_substitutions_file_name
                .to_str()
                .unwrap(),
        );

        // and parts
        let (test_parts_path, test_parts_file_name) = build_temp_csv_file(&temp_dir, "parts");

        let mut writer = csv::WriterBuilder::new()
            .quote_style(QuoteStyle::Always)
            .from_path(test_parts_path.clone())?;

        writer.serialize(TestPartRecord {
            manufacturer: "RES_MFR1".to_string(),
            mpn: "RES1".to_string(),
        })?;

        writer.flush()?;

        dump_file("parts", test_parts_path.clone())?;

        let parts_arg = format!("--parts {}", test_parts_file_name.to_str().unwrap());

        // and part mappings
        let (test_part_mappings_path, test_part_mappings_file_name) = build_temp_csv_file(&temp_dir, "part_mappings");

        let mut writer = csv::WriterBuilder::new()
            .quote_style(QuoteStyle::Always)
            .from_path(test_part_mappings_path.clone())?;

        // and a mapping for a resistor
        writer.serialize(TestPartMappingRecord {
            package: Some("R_0402_1005Metric".to_string()),
            val: Some("330R 1/16W 5%".to_string()),
            // maps to
            manufacturer: "RES_MFR1".to_string(),
            mpn: "RES1".to_string(),
            ..TestPartMappingRecord::kicad_defaults()
        })?;

        writer.flush()?;

        dump_file("part mappings", test_part_mappings_path.clone())?;

        let part_mappings_arg = format!(
            "--part-mappings {}",
            test_part_mappings_file_name
                .to_str()
                .unwrap()
        );

        let (test_csv_output_path, test_csv_output_file_name) = build_temp_csv_file(&temp_dir, "output");
        let csv_output_arg = format!(
            "--output {}",
            test_csv_output_file_name
                .to_str()
                .unwrap()
        );

        // and
        let (test_trace_log_path, test_trace_log_file_name) = build_temp_file(&temp_dir, "trace", "log");
        let trace_log_arg = format!(
            "--trace {}",
            test_trace_log_file_name
                .to_str()
                .unwrap()
        );

        // and
        let expected_part_mapping_tree = indoc! {"
            Mapping Result
            └── R1 (package: 'R_0402_1005Metric', val: '330R')
                └── Substituted (package: 'R_0402_1005Metric', val: '330R 1/16W 5%'), by (package_pattern: 'R_0402_1005Metric', val_pattern: '330R')
                    └── manufacturer: 'RES_MFR1', mpn: 'RES1' (Auto-selected)
        "};

        // and
        let expected_csv_content = indoc! {r#"
            "RefDes","Manufacturer","Mpn","Place","PcbSide","X","Y","Rotation"
            "R1","RES_MFR1","RES1","true","Top","10","110","-179.999"
        "#}
        .to_string();

        // when
        create_configure_and_build(&temp_dir, &trace_log_arg, vec![], vec![
            "--eda kicad",
            placements_arg.as_str(),
            parts_arg.as_str(),
            part_mappings_arg.as_str(),
            csv_output_arg.as_str(),
            substitutions_arg.as_str(),
        ]);

        // and
        let trace_content: String = read_to_string(test_trace_log_path.clone())?;
        println!("{}", trace_content);

        let expected_substitutions_file_1_message = format!(
            "Loaded 1 substitution rules from {}\n",
            test_global_substitutions_file_name
                .to_str()
                .unwrap()
        );

        assert_contains_inorder!(trace_content, [
            "Loaded 1 placements\n",
            expected_substitutions_file_1_message.as_str(),
            "Loaded 1 parts\n",
            "Assembly variant: default\n",
            "Ref_des list: \n",
            "Matched 1 placements for assembly variant\n",
            expected_part_mapping_tree,
            "All placements mapped!\n",
        ]);

        // and
        let csv_output_file = assert_fs::NamedTempFile::new(test_csv_output_path).unwrap();
        let csv_content = read_to_string(csv_output_file)?;
        println!("{}", csv_content);

        assert_csv_content(csv_content, expected_csv_content);

        // `VARB-10`, in the standard format, the default, with headers.
        let bom_content = read_to_string(temp_dir.path().join("job1_bom.csv"))?;
        assert_csv_content(
            bom_content,
            indoc! {r#"
                "RefDesSet","Manufacturer","Mpn","Quantity"
                "R1","RES_MFR1","RES1","1"
            "#}
            .to_string(),
        );

        Ok(())
    }

    /// See `build` test, this test is focussed on EasyEDA specifics
    #[test]
    fn build_easyeda_using_default_assembly_variant() -> Result<(), std::io::Error> {
        // and
        let temp_dir = tempdir()?;

        // and placements
        let (test_placements_path, test_placements_file_name) = build_temp_csv_file(&temp_dir, "placements-all-pos");

        let mut writer = csv::WriterBuilder::new()
            .quote_style(QuoteStyle::Always)
            .delimiter(b'\t')
            .from_path(test_placements_path.clone())?;

        writer.serialize(TestEasyEdaPlacementRecord {
            designator: "R1".to_string(),
            device: "R_0402_1005Metric".to_string(),
            value: "330R".to_string(),
            layer: "T".to_string(),
            x: format!("{}mm", Decimal::from(10)),
            y: format!("{}mm", Decimal::from(110)),
            rotation: dec!(359.999),
        })?;

        writer.flush()?;

        dump_file("placements", test_placements_path.clone())?;

        // FIXME EasyESAPro doesn't quote the headers

        // FIXME EasyEDAPro (at least on OSX) exports pick-and-place files in UTF-16LE format.
        //       However the CSV library used only supports UTF-8, so we need to transcode the
        //       generated file into the correct format.
        //       Currently users must export their files, then convert them before using them with
        //       this tool.

        // FIXME EasyEDAPro adds spurious tab characters at the end of each non-header line.
        //       These need to be stripped before the CSV file is read.

        let placements_arg = format!(
            "--placements {}",
            test_placements_file_name
                .to_str()
                .unwrap()
        );

        // and global substitutions
        let (test_global_substitutions_path, test_global_substitutions_file_name) =
            build_temp_csv_file(&temp_dir, "global-substitutions");

        let mut writer = csv::WriterBuilder::new()
            .quote_style(QuoteStyle::Always)
            .from_path(test_global_substitutions_path.clone())?;

        writer.serialize(TestEasyEdaSubstitutionRecord {
            eda: "EasyEda".to_string(),
            device_pattern: "R_0402_1005Metric".to_string(),
            value_pattern: "330R".to_string(),
            device: "R_0402_1005Metric".to_string(),
            value: "330R 1/16W 5%".to_string(),
        })?;

        writer.flush()?;

        dump_file("global substitutions", test_placements_path.clone())?;

        let substitutions_arg = format!(
            "--global-substitutions {}",
            test_global_substitutions_file_name
                .to_str()
                .unwrap(),
        );

        // and parts
        let (test_parts_path, test_parts_file_name) = build_temp_csv_file(&temp_dir, "parts");

        let mut writer = csv::WriterBuilder::new()
            .quote_style(QuoteStyle::Always)
            .from_path(test_parts_path.clone())?;

        writer.serialize(TestPartRecord {
            manufacturer: "RES_MFR1".to_string(),
            mpn: "RES1".to_string(),
        })?;

        writer.flush()?;

        dump_file("parts", test_parts_path.clone())?;

        let parts_arg = format!("--parts {}", test_parts_file_name.to_str().unwrap());

        // and part mappings
        let (test_part_mappings_path, test_part_mappings_file_name) = build_temp_csv_file(&temp_dir, "part_mappings");

        let mut writer = csv::WriterBuilder::new()
            .quote_style(QuoteStyle::Always)
            .from_path(test_part_mappings_path.clone())?;

        // and a mapping for a resistor
        writer.serialize(TestPartMappingRecord {
            device: Some("R_0402_1005Metric".to_string()),
            value: Some("330R 1/16W 5%".to_string()),
            // maps to
            manufacturer: "RES_MFR1".to_string(),
            mpn: "RES1".to_string(),
            ..TestPartMappingRecord::easyeda_defaults()
        })?;

        writer.flush()?;

        dump_file("part mappings", test_part_mappings_path.clone())?;

        let part_mappings_arg = format!(
            "--part-mappings {}",
            test_part_mappings_file_name
                .to_str()
                .unwrap()
        );

        let (test_csv_output_path, test_csv_output_file_name) = build_temp_csv_file(&temp_dir, "output");
        let csv_output_arg = format!(
            "--output {}",
            test_csv_output_file_name
                .to_str()
                .unwrap()
        );

        // and
        let (test_trace_log_path, test_trace_log_file_name) = build_temp_file(&temp_dir, "trace", "log");
        let trace_log_arg = format!(
            "--trace {}",
            test_trace_log_file_name
                .to_str()
                .unwrap()
        );

        // and
        let expected_part_mapping_tree = indoc! {"
            Mapping Result
            └── R1 (device: 'R_0402_1005Metric', value: '330R')
                └── Substituted (device: 'R_0402_1005Metric', value: '330R 1/16W 5%'), by (device_pattern: 'R_0402_1005Metric', value_pattern: '330R')
                    └── manufacturer: 'RES_MFR1', mpn: 'RES1' (Auto-selected)
        "};

        // and
        let expected_csv_content = indoc! {r#"
            "RefDes","Manufacturer","Mpn","Place","PcbSide","X","Y","Rotation"
            "R1","RES_MFR1","RES1","true","Top","10","110","-0.001"
        "#}
        .to_string();

        // when
        create_configure_and_build(&temp_dir, &trace_log_arg, vec![], vec![
            "--eda easyeda",
            placements_arg.as_str(),
            parts_arg.as_str(),
            part_mappings_arg.as_str(),
            csv_output_arg.as_str(),
            substitutions_arg.as_str(),
        ]);

        // and
        let trace_content: String = read_to_string(test_trace_log_path.clone())?;
        println!("{}", trace_content);

        let expected_substitutions_file_1_message = format!(
            "Loaded 1 substitution rules from {}\n",
            test_global_substitutions_file_name
                .to_str()
                .unwrap()
        );

        assert_contains_inorder!(trace_content, [
            "Loaded 1 placements\n",
            expected_substitutions_file_1_message.as_str(),
            "Loaded 1 parts\n",
            "Assembly variant: default\n",
            "Ref_des list: \n",
            "Matched 1 placements for assembly variant\n",
            expected_part_mapping_tree,
            "All placements mapped!\n",
        ]);

        // and
        let csv_output_file = assert_fs::NamedTempFile::new(test_csv_output_path).unwrap();
        let csv_content = read_to_string(csv_output_file)?;
        println!("{}", csv_content);

        assert_csv_content(csv_content, expected_csv_content);

        Ok(())
    }

    #[test]
    fn version() {
        // given
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_variantbuilder_cli"));

        // when
        cmd.args(["-V"])
            // then
            .assert()
            .success()
            .stderr(print("stderr"))
            .stdout(print("stdout").and(predicate::str::diff("variantbuilder_cli 0.1.0\n")));
    }

    #[derive(Debug, serde::Serialize)]
    #[serde(rename_all(serialize = "PascalCase"))]
    struct TestDiptracePlacementRecord {
        ref_des: String,
        name: String,
        value: String,
        side: String,
        x: Decimal,
        y: Decimal,
        /// Positive values indicate anti-clockwise rotation
        /// Range is 0 - < 360
        /// Rounding occurs on the 3rd decimal, e.g. 359.991 rounds to 359.99, 359.995 rounds to 360, then gets converted to 0.
        rotation: Decimal,
    }

    #[derive(Debug, serde::Serialize)]
    #[serde(rename_all(serialize = "PascalCase"))]
    struct TestKiCadPlacementRecord {
        #[serde(rename(serialize = "Ref"))]
        ref_des: String,
        package: String,
        val: String,
        side: String,
        #[serde(rename(serialize = "PosX"))]
        x: Decimal,
        #[serde(rename(serialize = "PosY"))]
        y: Decimal,
        /// Positive values indicate anti-clockwise rotation
        /// Range is >-180 to +180.
        /// No rounding.
        /// Values are truncated to 3 decimal places in the UI.
        #[serde(rename(serialize = "Rot"))]
        rotation: Decimal,
    }

    #[derive(Debug, serde::Serialize)]
    #[serde(rename_all(serialize = "PascalCase"))]
    struct TestEasyEdaPlacementRecord {
        designator: String,
        device: String,
        value: String,
        layer: String,

        /// This has the format '<decimal-value><unit>', See ['EasyEdaUnitParser']
        #[serde(rename(serialize = "Mid X"))]
        x: String,
        /// This has the format '<decimal-value><unit>', See ['EasyEdaUnitParser']
        #[serde(rename(serialize = "Mid Y"))]
        y: String,
        /// Positive values indicate anti-clockwise rotation.
        /// Range is >=0 to 359.999
        /// Rounding occurs on the 4th decimal, e.g. 359.9994 rounds to 359.999 and 359.995 rounds to 360, then gets converted to 0.
        rotation: Decimal,
    }

    #[derive(Debug, serde::Serialize)]
    #[serde(rename_all(serialize = "PascalCase"))]
    struct TestPartRecord {
        manufacturer: String,
        mpn: String,
    }

    #[derive(Debug, serde::Serialize)]
    #[serde(rename_all(serialize = "PascalCase"))]
    struct TestAssemblyRuleRecord {
        ref_des: String,
        manufacturer: String,
        mpn: String,
    }

    #[derive(Debug, serde::Serialize)]
    #[serde(rename_all(serialize = "PascalCase"))]
    struct TestDiptraceSubstitutionRecord {
        eda: String,
        name_pattern: String,
        value_pattern: String,
        name: String,
        value: String,
        comment: Option<String>,
    }

    #[derive(Debug, serde::Serialize)]
    #[serde(rename_all(serialize = "PascalCase"))]
    struct TestKiCadSubstitutionRecord {
        eda: String,
        package_pattern: String,
        val_pattern: String,
        package: String,
        val: String,
    }

    #[derive(Debug, serde::Serialize)]
    #[serde(rename_all(serialize = "PascalCase"))]
    struct TestEasyEdaSubstitutionRecord {
        eda: String,
        device_pattern: String,
        value_pattern: String,
        device: String,
        value: String,
    }
}

#[cfg(test)]
mod help {
    use std::process::Command;

    use assert_cmd::prelude::OutputAssertExt;
    use indoc::indoc;
    use predicates::prelude::*;
    use util::test::print;

    #[test]
    fn no_args() {
        // given
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_variantbuilder_cli"));

        // and
        let expected_output = indoc! {"
            Usage: variantbuilder_cli [OPTIONS] <COMMAND>

            Commands:
              create                 Create a variant builder's file, setting the options given
              create-assembly-rules  Create an assembly rules file, with no rules, and set the variant builder's assembly rules to it
              configure              Configure a variant builder, setting only the options given
              build                  Build a variant builder's variant
              bom                    List, confirm and unconfirm a variant builder's BOM items
              help                   Print this message or the help of the given subcommand(s)

            Options:
                  --trace [<TRACE>]  Trace log file
              -v, --verbose...       Increase logging verbosity
              -q, --quiet...         Decrease logging verbosity
              -h, --help             Print help
              -V, --version          Print version
        "};

        // TODO report issues with predicate::str::diff and clap
        //      * diff - if the only difference is trailing whitespace, diff fails, without showing a difference.
        //               steps to repeat: place closing quote for `indoc!` call on last line, instead of on a new line.
        //      * clap - if the argument has no comment, the argument details are display and trailing whitespace follows it,
        //               however, the trailing whitespace should not be in the output.
        //               steps to repeat: remove comment on `Opts::version`, run test.

        // when
        cmd
            // then
            .assert()
            .failure()
            .stderr(print("stderr").and(predicate::str::diff(expected_output)))
            .stdout(print("stdout"));
    }

    #[test]
    fn help_for_configure_subcommand() {
        // given
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_variantbuilder_cli"));

        // and
        let expected_output = indoc! {"
            Configure a variant builder, setting only the options given

            Usage: variantbuilder_cli configure [OPTIONS] --file <FILE>

            Options:
                  --file <FILE>
                      Variant builder file, <design name>_<variant name>.variant.json
                  --eda <EDA>
                      EDA tool [possible values: diptrace, kicad, easyeda]
                  --load-out <SOURCE>
                      Load-out source
                  --placements <SOURCE>
                      Placements source
                  --parts <SOURCE>
                      Parts source
                  --part-mappings <SOURCE>
                      Part-mappings source
                  --global-substitutions [<SOURCE>...]
                      Global substitution sources, shared by designs, none to clear them
              -v, --verbose...
                      Increase logging verbosity
                  --design-substitutions [<SOURCE>...]
                      Design substitution sources, applied before the global ones, none to clear them
              -q, --quiet...
                      Decrease logging verbosity
                  --ref-des-exclusion-list [<REF_DES>...]
                      List of reference designators to exclude (test-pads, fiducials, etc), none to clear it
                  --ref-des-no-place-list [<REF_DES>...]
                      List of reference designators not to place (do-not-fit, etc), none to clear it
                  --assembly-rules <SOURCE>
                      Assembly rules source
                  --output <FILE>
                      Output CSV file [default: <name>_placements.csv]
                  --output-bom <FILE>
                      Output BOM CSV file [default: <name>_bom.csv]
                  --bom-format <FORMAT>
                      Output BOM format [possible values: standard, jlc-pcba]
                  --ref-des-list [<REF_DES>...]
                      List of reference designators for assembly variant (all if there are none), none to clear it
                  --clear <OPTION>...
                      Options to clear [possible values: eda, load-out, placements, parts, part-mappings, assembly-rules, output, output-bom]
              -h, --help
                      Print help
        "};

        // TODO report issues with clap
        //      * clap - unable to find clap derive documentation for `value_delimiter`
        //               a big gotcha was that it's not possible to use a STRING for the delimiter and
        //               only a CHARACTER is acceptable, i.e. use single quotes around a character.
        //               the error was: '^^^ the trait `IntoResettable<char>` is not implemented for `&str`'

        // when
        cmd.args(["configure", "--help"])
            // then
            .assert()
            .success()
            .stderr(print("stderr"))
            .stdout(print("stdout").and(predicate::str::diff(expected_output)));
    }
}
