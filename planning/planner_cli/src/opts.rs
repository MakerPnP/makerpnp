#![deny(missing_docs)]

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use clap::{Args, Parser, Subcommand, ValueEnum};
use clap_verbosity_flag::{InfoLevel, Verbosity};
use cli::args::{
    AddOrRemoveOperationArg, BomFormatArg, EdaToolArg, PcbSideArg, PlacementOperationArg, SetOrClearOperationArg,
    TaskActionArg, TaskKindArg,
};
use cli::parsers::{dimensions_decimal_parser, vector2_decimal_parser};
use nalgebra::Vector2;
use planner_app::{Event, ProcessEdit};
use planning::design::DesignName;
use planning::file::FileReference;
use planning::placement::PlacementSortingItem;
use planning::process::ProcessReference;
use planning::variant::VariantName;
use pnp::object_path::ObjectPath;
use pnp::panel::{DesignSizing, Dimensions, PcbUnitPositioning};
use pnp::pcb::PcbUnitNumber;
use pnp::reference::Reference;
use regex::Regex;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use stores::load_out::LoadOutSource;
use stores::package_mappings::PackageMappingsSource;
use stores::packages::PackagesSource;
use stores::parts::PartsSource;
use stores_app::TableKind;
use thiserror::Error;

#[derive(Parser, Debug)]
#[command(name = "planner_cli")]
#[command(bin_name = "planner_cli")]
#[command(version, about, long_about = None)]
pub(crate) struct Opts {
    #[command(subcommand)]
    pub(crate) command: ModeCommand,

    /// Trace log file
    #[arg(long, num_args = 0..=1, default_missing_value = "trace.log")]
    pub(crate) trace: Option<PathBuf>,

    #[command(flatten)]
    pub(crate) verbose: Verbosity<InfoLevel>,
}

#[derive(Debug, Subcommand)]
pub(crate) enum ModeCommand {
    /// Project mode
    Project(ProjectArgs),

    /// PCB mode
    Pcb(PcbCommandArgs),

    /// Process mode, to define a process's operations and tasks
    Process(ProcessCommandArgs),

    /// Parts mode, to use a parts data source
    Parts(PartsCommandArgs),

    /// Table mode, to show a data source's records as a table, and change part mappings, substitutions, assembly rules
    /// and parts
    Table(TableCommandArgs),
}

#[derive(Debug, Parser)]
pub(crate) struct TableCommandArgs {
    /// The kind of data source
    #[arg(long, value_name = "KIND")]
    pub(crate) kind: TableKindArg,

    /// The EDA tool whose placements the data source has, for 'eda-placements'
    #[arg(long, value_name = "EDA_TOOL", required_if_eq("kind", "eda-placements"))]
    pub(crate) eda_tool: Option<EdaToolArg>,

    /// The BOM's format, for 'bom'
    #[arg(long, value_name = "FORMAT", required_if_eq("kind", "bom"))]
    pub(crate) bom_format: Option<BomFormatArg>,

    /// The data source, a CSV file, e.g. 'bom.csv'
    #[arg(long, value_name = "SOURCE")]
    pub(crate) source: PartsSource,

    #[command(subcommand)]
    pub(crate) command: TableCommand,
}

#[derive(Debug, Subcommand)]
pub(crate) enum TableCommand {
    /// List the table, as CSV, with its columns as the headers
    List {
        /// List each row's key first, in a 'Key' column, by which the other commands name a row
        #[arg(long)]
        keys: bool,
    },
    /// Add a row, after the others, a part mapping, e.g. 'add --eda diptrace --pattern name=/R.*/ --manufacturer RESCO
    /// --mpn RES1', a substitution, e.g. 'add --eda diptrace --pattern name=R0402 --value name=RES_0402', an assembly
    /// rule, e.g. 'add --ref-des R1 --manufacturer RESCO --mpn RES1', or a part, e.g. 'add --manufacturer RESCO --mpn
    /// RES1 --value LCSC=C1234'
    Add {
        #[command(flatten)]
        values: NewRowArgs,
    },
    /// Set a row's values, keeping those not named, e.g. 'set --row 1 --mpn RES2 --where-mpn RES1'
    Set {
        #[command(flatten)]
        row: RowArgs,
        #[command(flatten)]
        values: RowValuesArgs,
        #[command(flatten)]
        check: WhereRowArgs,
    },
    /// Remove a row, e.g. 'remove --row 1'
    Remove {
        #[command(flatten)]
        row: RowArgs,
        #[command(flatten)]
        check: WhereRowArgs,
    },
    /// Move a row to before another, or to the end, e.g. 'move --row 2 --before 0'
    #[command(group = clap::ArgGroup::new("to").required(true).args(["before", "to_end"]))]
    Move {
        #[command(flatten)]
        row: RowArgs,
        /// The key of the row to move it before, as 'list --keys' lists it
        #[arg(long, value_name = "KEY")]
        before: Option<String>,
        /// Move it to the end
        #[arg(long)]
        to_end: bool,
        #[command(flatten)]
        check: WhereRowArgs,
    },
    /// Add columns to the table, those an EDA tool's rows need that it doesn't have, e.g. 'add-columns --eda kicad', or
    /// named, with where they go, e.g. 'add-columns --column Notes --last'
    #[command(group = clap::ArgGroup::new("to_add").required(true).args(["eda", "columns"]))]
    #[command(group = clap::ArgGroup::new("position").args(["first", "last", "before", "after"]))]
    AddColumns {
        /// The EDA tool whose fields' columns are added, those the table doesn't have, where the data source puts them
        #[arg(long, value_name = "EDA_TOOL", conflicts_with = "position")]
        eda: Option<EdaToolArg>,
        /// A column to add, named as the data source is to name it, e.g. 'Notes'; repeat it for each column, which are
        /// added in the order given
        #[arg(long = "column", value_name = "NAME", requires = "position")]
        columns: Vec<String>,
        /// Add the columns first
        #[arg(long)]
        first: bool,
        /// Add the columns last
        #[arg(long)]
        last: bool,
        /// Add the columns before the column, named as 'list' names it
        #[arg(long, value_name = "COLUMN")]
        before: Option<String>,
        /// Add the columns after the column, named as 'list' names it
        #[arg(long, value_name = "COLUMN")]
        after: Option<String>,
    },
}

#[derive(Debug, Args)]
pub(crate) struct RowArgs {
    /// The row's key, as 'list --keys' lists it
    #[arg(long, value_name = "KEY")]
    pub(crate) row: String,
}

/// A new row's values: a part mapping's, a substitution's, an assembly rule's, or a part's.
#[derive(Debug, Args)]
pub(crate) struct NewRowArgs {
    /// The EDA tool whose placements it maps, or substitutes, needed for a part mapping and a substitution
    #[arg(long, value_name = "EDA_TOOL")]
    pub(crate) eda: Option<EdaToolArg>,
    /// A field's pattern, a value matched exactly, or a regular expression between '/'s, e.g. 'name=/R.*/'; repeat it
    /// for each field
    #[arg(long = "pattern", value_name = "FIELD=PATTERN", value_parser = parse_field_pattern)]
    pub(crate) patterns: Vec<(String, String)>,
    /// An assembly rule's designator, e.g. 'R1', needed for an assembly rule
    #[arg(long, value_name = "REF_DES")]
    pub(crate) ref_des: Option<String>,
    /// A part mapping's, an assembly rule's, or a part's manufacturer, e.g. 'RESCO', needed for each
    #[arg(long, value_name = "MANUFACTURER")]
    pub(crate) manufacturer: Option<String>,
    /// A part mapping's, an assembly rule's, or a part's manufacturer part number, e.g. 'RES1', needed for each
    #[arg(long, value_name = "MPN")]
    pub(crate) mpn: Option<String>,
    /// A substitution's value for a field, e.g. 'name=RES_0402', or a part's other value, by its name, e.g.
    /// 'LCSC=C1234'; repeat it for each
    #[arg(long = "value", value_name = "FIELD=VALUE", value_parser = parse_field_value)]
    pub(crate) values: Vec<(String, String)>,
    /// A substitution's comment
    #[arg(long, value_name = "COMMENT")]
    pub(crate) comment: Option<String>,
}

/// A row's values to set, at least one: a part mapping's, a substitution's, an assembly rule's, or a part's.
#[derive(Debug, Args)]
#[group(required = true, multiple = true)]
pub(crate) struct RowValuesArgs {
    /// The EDA tool whose placements it maps, or substitutes
    #[arg(long, value_name = "EDA_TOOL")]
    pub(crate) eda: Option<EdaToolArg>,
    /// A field's pattern, a value matched exactly, or a regular expression between '/'s, e.g. 'name=/R.*/'; repeat it
    /// for each field
    #[arg(long = "pattern", value_name = "FIELD=PATTERN", value_parser = parse_field_pattern)]
    pub(crate) patterns: Vec<(String, String)>,
    /// An assembly rule's designator, e.g. 'R1'
    #[arg(long, value_name = "REF_DES")]
    pub(crate) ref_des: Option<String>,
    /// A part mapping's, an assembly rule's, or a part's manufacturer, e.g. 'RESCO'
    #[arg(long, value_name = "MANUFACTURER")]
    pub(crate) manufacturer: Option<String>,
    /// A part mapping's, an assembly rule's, or a part's manufacturer part number, e.g. 'RES1'
    #[arg(long, value_name = "MPN")]
    pub(crate) mpn: Option<String>,
    /// A substitution's value for a field, e.g. 'name=RES_0402', or a part's other value, by its name, e.g.
    /// 'LCSC=C1234'; repeat it for each
    #[arg(long = "value", value_name = "FIELD=VALUE", value_parser = parse_field_value)]
    pub(crate) values: Vec<(String, String)>,
    /// A substitution's comment
    #[arg(long, value_name = "COMMENT")]
    pub(crate) comment: Option<String>,
}

/// The values the row named with '--row' has, as the user saw them, such as with 'list', so the change is refused if
/// it doesn't have them now, as another row may be in its place. They check the row; they don't choose it. Defaults to
/// the values read before the change is made.
#[derive(Debug, Args)]
pub(crate) struct WhereRowArgs {
    /// Change the row only where its EDA tool is this
    #[arg(long, value_name = "EDA_TOOL")]
    pub(crate) where_eda: Option<EdaToolArg>,
    /// Change the row only where a field's pattern is this, e.g. 'name=/R.*/'; repeat it for each field
    #[arg(long = "where-pattern", value_name = "FIELD=PATTERN", value_parser = parse_field_pattern)]
    pub(crate) where_patterns: Vec<(String, String)>,
    /// Change an assembly rule only where its designator is this
    #[arg(long, value_name = "REF_DES")]
    pub(crate) where_ref_des: Option<String>,
    /// Change a part mapping, an assembly rule, or a part, only where its manufacturer is this
    #[arg(long, value_name = "MANUFACTURER")]
    pub(crate) where_manufacturer: Option<String>,
    /// Change a part mapping, an assembly rule, or a part, only where its manufacturer part number is this
    #[arg(long, value_name = "MPN")]
    pub(crate) where_mpn: Option<String>,
    /// Change a substitution only where a field's value is this, e.g. 'name=RES_0402', or a part where its other value
    /// is, e.g. 'LCSC=C1234'; repeat it for each
    #[arg(long = "where-value", value_name = "FIELD=VALUE", value_parser = parse_field_value)]
    pub(crate) where_values: Vec<(String, String)>,
    /// Change a substitution only where its comment is this
    #[arg(long, value_name = "COMMENT")]
    pub(crate) where_comment: Option<String>,
}

/// A field's pattern, as 'FIELD=PATTERN', the field's name as it's written; an EDA tool's is used in lower case, such as
/// 'name'.
fn parse_field_pattern(value: &str) -> Result<(String, String), String> {
    parse_field(value, "FIELD=PATTERN")
}

/// A field's value, as 'FIELD=VALUE', the field's name as it's written, as a part's other value's name is matched in
/// any case with the data source's; an EDA tool's is used in lower case, such as 'name' (`STORE-20`).
fn parse_field_value(value: &str) -> Result<(String, String), String> {
    parse_field(value, "FIELD=VALUE")
}

fn parse_field(value: &str, expected: &str) -> Result<(String, String), String> {
    value
        .split_once('=')
        .map(|(field, value)| (field.to_string(), value.to_string()))
        .filter(|(field, _value)| !field.is_empty())
        .ok_or_else(|| format!("Expected '{}'. value: '{}'", expected, value))
}

/// The kinds of data source shown as a table.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum TableKindArg {
    /// A design's placements, from an EDA tool's file, see '--eda-tool'
    EdaPlacements,
    /// Part mappings
    PartMappings,
    /// Substitutions
    Substitutions,
    /// Assembly rules
    AssemblyRules,
    /// Parts, each with its other values
    Parts,
    /// A variant's placements, as built
    Placements,
    /// A variant's BOM, as built
    Bom,
}

impl TableKindArg {
    /// The kind of table, with the EDA tool, which only EDA placements have, and the format, which only a BOM has.
    pub(crate) fn build(
        &self,
        eda_tool: Option<&EdaToolArg>,
        bom_format: Option<BomFormatArg>,
    ) -> Result<TableKind, String> {
        Ok(match self {
            TableKindArg::EdaPlacements => TableKind::EdaPlacements {
                eda_tool: eda_tool
                    .ok_or_else(|| "'--eda-tool' is required for 'eda-placements'".to_string())?
                    .build(),
            },
            TableKindArg::PartMappings => TableKind::PartMappings,
            TableKindArg::Substitutions => TableKind::Substitutions,
            TableKindArg::AssemblyRules => TableKind::AssemblyRules,
            TableKindArg::Parts => TableKind::Parts,
            TableKindArg::Placements => TableKind::Placements,
            TableKindArg::Bom => TableKind::Bom {
                format: bom_format
                    .ok_or_else(|| "'--bom-format' is required for 'bom'".to_string())?
                    .build(),
            },
        })
    }
}

#[derive(Debug, Parser)]
pub(crate) struct PartsCommandArgs {
    /// Parts data source, a CSV file with 'Manufacturer' and 'Mpn' headers, e.g. 'parts.csv'
    #[arg(long, value_name = "SOURCE")]
    pub(crate) source: PartsSource,

    #[command(subcommand)]
    pub(crate) command: PartsCommand,
}

#[derive(Debug, Subcommand)]
pub(crate) enum PartsCommand {
    /// List the parts, as CSV, with each part's other values
    List,
    /// Add a part, after the others, e.g. 'add --manufacturer RESCO --mpn RES1 --value LCSC=C1234'
    Add {
        #[command(flatten)]
        part: PartArgs,
        /// Another value of the part, by name, e.g. 'LCSC=C1234'; repeat it for each value
        #[arg(long = "value", value_name = "NAME=VALUE", value_parser = parse_part_value)]
        values: Vec<(String, String)>,
        #[command(flatten)]
        revision: RevisionArgs,
    },
    /// Set a part's other values, keeping those not named, e.g. 'set --manufacturer RESCO --mpn RES1 --value LCSC=C1'
    Set {
        #[command(flatten)]
        part: PartArgs,
        /// Another value of the part, by name, e.g. 'LCSC=C1234'; repeat it for each value
        #[arg(long = "value", value_name = "NAME=VALUE", value_parser = parse_part_value, required = true)]
        values: Vec<(String, String)>,
        #[command(flatten)]
        revision: RevisionArgs,
    },
    /// Remove a part, e.g. 'remove --manufacturer RESCO --mpn RES1'
    Remove {
        #[command(flatten)]
        part: PartArgs,
        #[command(flatten)]
        revision: RevisionArgs,
    },
}

#[derive(Debug, Args)]
pub(crate) struct PartArgs {
    /// The part's manufacturer, e.g. 'RESCO'
    #[arg(long, value_name = "MANUFACTURER")]
    pub(crate) manufacturer: String,
    /// The part's manufacturer part number, e.g. 'RES1'
    #[arg(long, value_name = "MPN")]
    pub(crate) mpn: String,
}

#[derive(Debug, Args)]
pub(crate) struct RevisionArgs {
    /// The revision of the parts the change is based on, as logged when they were loaded, e.g. by 'list'. The change
    /// is refused if the parts have changed since. Defaults to the revision read before the change is made.
    #[arg(long, value_name = "REVISION")]
    pub(crate) revision: Option<String>,
}

/// A part's value, as 'NAME=VALUE'.
fn parse_part_value(value: &str) -> Result<(String, String), String> {
    value
        .split_once('=')
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .filter(|(name, _value)| !name.is_empty())
        .ok_or_else(|| format!("Expected 'NAME=VALUE'. value: '{}'", value))
}

#[derive(Debug, Parser)]
pub(crate) struct ProcessCommandArgs {
    /// Specify a process context, e.g. 'glue_and_wave.process.json'
    #[arg(long, value_name = "PROCESS_FILE")]
    pub(crate) process_file: PathBuf,

    #[command(subcommand)]
    pub(crate) command: ProcessCommand,
}

#[derive(Debug, Subcommand)]
pub(crate) enum ProcessCommand {
    /// Create a process file
    Create {
        /// Process reference, e.g. 'glue_and_wave'
        #[arg(long)]
        reference: ProcessReference,

        /// The process to start from, otherwise the process has no operations
        #[arg(long, value_parser = clap::builder::PossibleValuesParser::new(["pnp", "manual"]))]
        preset: Option<String>,
    },
    /// Change the process's reference
    SetReference {
        /// Process reference, e.g. 'glue_and_wave'
        #[arg(long)]
        reference: ProcessReference,
    },
    /// Add an operation, after the others
    AddOperation {
        /// Operation reference, e.g. 'apply_glue'
        #[arg(long)]
        operation: Reference,
    },
    /// Remove an operation
    RemoveOperation {
        /// Operation reference
        #[arg(long)]
        operation: Reference,
    },
    /// Add a task to an operation, after its other tasks
    AddTask {
        /// Operation reference
        #[arg(long)]
        operation: Reference,

        /// Task reference, e.g. 'wave_solder'
        #[arg(long)]
        task: Reference,

        /// What the task does, as far as the planner needs to know
        #[arg(long)]
        kind: TaskKindArg,
    },
    /// Remove a task from an operation
    RemoveTask {
        /// Operation reference
        #[arg(long)]
        operation: Reference,

        /// Task reference
        #[arg(long)]
        task: Reference,
    },
    /// Add a rule
    AddRule {
        /// Rule reference
        #[arg(long, value_parser = clap::builder::PossibleValuesParser::new(planner_app::PROCESS_RULES))]
        rule: String,
    },
    /// Remove a rule
    RemoveRule {
        /// Rule reference
        #[arg(long)]
        rule: Reference,
    },
}

#[derive(Debug, Parser)]
pub(crate) struct ProjectArgs {
    /// Path
    #[arg(long, default_value = ".")]
    pub(crate) path: PathBuf,

    /// Project name
    #[arg(long, value_name = "PROJECT_NAME")]
    pub(crate) project: String,

    #[command(subcommand)]
    pub(crate) command: ProjectCommand,
}

#[derive(Debug, Parser)]
pub(crate) struct PcbCommandArgs {
    /// Specify a PCB context
    #[arg(long, value_name = "PCB_FILE")]
    pub(crate) pcb_file: PathBuf,

    #[command(subcommand)]
    pub(crate) command: PcbCommand,
}

#[derive(Debug, Subcommand)]
pub(crate) enum PcbCommand {
    /// Create a PCB file
    Create {
        /// Name of the PCB, e.g. 'panel_1'
        #[arg(long)]
        name: String,

        /// The number of individual PCB units. 1 = single, >1 = panel
        #[arg(long)]
        units: u16,

        /// The mapping of designs to units e.g. '1=design_a,2=design_b,3=design_a,4=design_b'. unit is 1-based.
        #[arg(long, required = true, value_parser = parse_design_kv, num_args = 1.., value_delimiter = ',')]
        design: Vec<(PcbUnitNumber, DesignName)>,
    },
    /// Configure a PCB
    ConfigurePanelSizing {
        /// Edge rails (left,right,top,bottom) e.g. 'left=5,right=5,top=10,bottom=10'.
        #[arg(long, value_name = "DIMENSIONS", value_parser = dimensions_decimal_parser)]
        edge_rails: Option<Dimensions<Decimal>>,

        /// PCB size (x,y) e.g. 'x=100,y=100'.
        #[arg(long, value_name = "VECTOR2", value_parser = vector2_decimal_parser)]
        size: Option<Vector2<Decimal>>,

        // TODO fiducials
        /// Design sizing (e.g. 'design_a:origin=x=15.25,y=15.25:offset=x=-10.0,y=-10.0:size=x=30.5,y=30.5')
        #[arg(long, value_name = "DESIGN_SIZING", action = clap::ArgAction::Append)]
        design_sizing: Vec<DesignSizingArgs>,

        /// PCB unit positioning (e.g. '1:offset=x=10,y=10:rotation=90')
        #[arg(long, value_name = "PCB_UNIT_POSITIONING", action = clap::ArgAction::Append)]
        pcb_unit_position: Vec<PcbUnitPositioningArgs>,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct PcbUnitPositioningArgs {
    unit: PcbUnitNumber,
    offset: Vector2<Decimal>,
    /// positive anti-clockwise rotation in degrees
    rotation: Decimal,
}

// FIXME It would be better if this mod was deleted and handled by clap after adding appropriate attributes to `DesignSizingArgs`
mod pcb_unit_positioning {
    use std::num::ParseIntError;
    use std::str::FromStr;

    use cli::parsers::vector2_decimal_parser;
    use pnp::pcb::PcbUnitNumber;
    use rust_decimal::Decimal;
    use thiserror::Error;

    use crate::opts::PcbUnitPositioningArgs;

    impl FromStr for PcbUnitPositioningArgs {
        type Err = String;

        fn from_str(s: &str) -> Result<Self, Self::Err> {
            pcb_unit_position_parser(s).map_err(|e| e.to_string())
        }
    }

    #[derive(Error, Debug)]
    enum PcbUnitPositioningParserError {
        #[error("Invalid format, expected '<unit>:offset=x=<x>,y=<y>':rotation=<degrees>")]
        InvalidFormat(String),
        #[error("Invalid unit: '{0}', expected a number > 0, cause: {1}")]
        InvalidUnit(String, ParseIntError),
        #[error("Invalid origin: '{0}'")]
        InvalidOrigin(String),
        #[error("Missing offset")]
        MissingOffset,
        #[error("Invalid rotation: '{0}', cause: {1}")]
        InvalidRotation(String, rust_decimal::Error),
        #[error("Missing rotation")]
        MissingRotation,
    }

    /// e.g. '1:offset=x=12,y=7:rotation=0'
    fn pcb_unit_position_parser(s: &str) -> Result<PcbUnitPositioningArgs, PcbUnitPositioningParserError> {
        let (pcb_unit_str, rest) = s
            .split_once(':')
            .ok_or(PcbUnitPositioningParserError::InvalidFormat(s.to_string()))?;

        let unit: PcbUnitNumber = pcb_unit_str
            .parse::<PcbUnitNumber>()
            .map_err(|error| PcbUnitPositioningParserError::InvalidUnit(pcb_unit_str.to_string(), error))?;

        let parts = rest.split(':').peekable();

        let required_keys = ["offset", "rotation"];

        let mut offset = None;
        let mut rotation = None;

        for label_chunk in parts {
            let (label, rest) = label_chunk
                .split_once('=')
                .ok_or_else(|| PcbUnitPositioningParserError::InvalidFormat(label_chunk.to_string()))?;

            if !required_keys.contains(&label) {
                return Err(PcbUnitPositioningParserError::InvalidFormat(s.to_string()));
            }

            println!("label: '{:?}' rest: '{:?}'", label, rest);
            match label {
                "offset" => {
                    let value = vector2_decimal_parser(rest).map_err(PcbUnitPositioningParserError::InvalidOrigin)?;
                    offset = Some(value);
                }
                "rotation" => {
                    let value = rest
                        .parse::<Decimal>()
                        .map_err(|e| PcbUnitPositioningParserError::InvalidRotation(rest.to_string(), e))?;
                    rotation = Some(value)
                }
                _ => return Err(PcbUnitPositioningParserError::InvalidFormat(s.to_string())),
            }
        }

        Ok(PcbUnitPositioningArgs {
            unit,
            offset: offset.ok_or(PcbUnitPositioningParserError::MissingOffset)?,
            rotation: rotation.ok_or(PcbUnitPositioningParserError::MissingRotation)?,
        })
    }
}

#[derive(Debug, Clone)]
pub(crate) struct DesignSizingArgs {
    name: DesignName,
    origin: Vector2<Decimal>,
    gerber_offset: Vector2<Decimal>,
    placement_offset: Vector2<Decimal>,
    size: Vector2<Decimal>,
}

// FIXME It would be better if this mod was deleted and handled by clap after adding appropriate attributes to `DesignSizingArgs`
mod design_sizing {
    use std::collections::HashMap;
    use std::str::FromStr;

    use cli::parsers::vector2_decimal_parser;
    use nalgebra::Vector2;
    use planning::design::{DesignName, DesignNameError};
    use rust_decimal::Decimal;
    use thiserror::Error;

    use crate::opts::DesignSizingArgs;

    #[derive(Error, Debug)]
    enum DesignSizingParserError {
        #[error("Invalid name: {0}")]
        InvalidName(DesignNameError),

        #[error("Missing origin")]
        MissingOrigin,
        #[error("Invalid origin: {0}")]
        InvalidOrigin(String),

        #[error("Missing gerber offset")]
        MissingGerberOffset,
        #[error("Invalid gerber offset: {0}")]
        InvalidGerberOffset(String),

        #[error("Missing placement offset")]
        MissingPlacementOffset,
        #[error("Invalid placement offset: {0}")]
        InvalidPlacementOffset(String),

        #[error("Missing size")]
        MissingSize,
        #[error("Invalid size: {0}")]
        InvalidSize(String),

        #[error(
            "Invalid format, expected '<name>:origin=x=<x>,y=<y>:g_offset=x=<x>,y=<y>:p_offset=x=<x>,y=<y>:size=x=<x>,y=<y>'"
        )]
        InvalidFormat(String),
    }

    impl FromStr for DesignSizingArgs {
        type Err = String;

        fn from_str(s: &str) -> Result<Self, Self::Err> {
            design_sizing_parser(s).map_err(|e| e.to_string())
        }
    }

    /// e.g. 'design_b:origin=x=20,y=25:offset=x=-10,y=-10:size=x=40,y=50'
    fn design_sizing_parser(s: &str) -> Result<DesignSizingArgs, DesignSizingParserError> {
        let (design_name, rest) = s
            .split_once(':')
            .ok_or(DesignSizingParserError::InvalidFormat(s.to_string()))?;

        let name: DesignName =
            DesignName::try_from(design_name.to_string()).map_err(DesignSizingParserError::InvalidName)?;

        let parts = rest.split(':').peekable();

        let required_keys = ["origin", "g_offset", "p_offset", "size"];

        let mut values: HashMap<&str, Vector2<Decimal>> = HashMap::with_capacity(required_keys.len());

        for label_chunk in parts {
            let (label, rest) = label_chunk
                .split_once('=')
                .ok_or_else(|| DesignSizingParserError::InvalidFormat(label_chunk.to_string()))?;

            if !required_keys.contains(&label) {
                return Err(DesignSizingParserError::InvalidFormat(s.to_string()));
            }

            let vector = vector2_decimal_parser(rest).map_err(|e| match label {
                "origin" => DesignSizingParserError::InvalidOrigin(e),
                "g_offset" => DesignSizingParserError::InvalidGerberOffset(e),
                "p_offset" => DesignSizingParserError::InvalidPlacementOffset(e),
                "size" => DesignSizingParserError::InvalidSize(e),
                _ => unreachable!(),
            })?;

            if let Some(_existing_key) = values.insert(label, vector) {
                // same key specified twice
                return Err(DesignSizingParserError::InvalidFormat(s.to_string()));
            }
        }

        Ok(DesignSizingArgs {
            name,
            origin: values
                .remove("origin")
                .ok_or(DesignSizingParserError::MissingOrigin)?,
            gerber_offset: values
                .remove("g_offset")
                .ok_or(DesignSizingParserError::MissingGerberOffset)?,
            placement_offset: values
                .remove("p_offset")
                .ok_or(DesignSizingParserError::MissingPlacementOffset)?,
            size: values
                .remove("size")
                .ok_or(DesignSizingParserError::MissingSize)?,
        })
    }
}

fn parse_design_kv(s: &str) -> Result<(u16, DesignName), String> {
    let mut split = s.splitn(2, '=');
    let key = split
        .next()
        .ok_or_else(|| format!("Missing key in '{}'", s))?;
    let value = split
        .next()
        .ok_or_else(|| format!("Missing value in '{}'", s))?;

    let key_parsed = key
        .parse::<u16>()
        .map_err(|e| format!("Invalid number '{}': {}", key, e))?;

    Ok((key_parsed, value.into()))
}

#[derive(Subcommand, Debug)]
//#[command(arg_required_else_help(true))]
pub(crate) enum ProjectCommand {
    /// Create a new job
    Create {
        /// The source for packages
        #[arg(long)]
        packages: Option<PackagesSource>,

        /// The source for part to package mappings
        #[arg(long)]
        package_mappings: Option<PackageMappingsSource>,
    },
    /// Add a PCB file to the project
    AddPcb {
        /// The path of the PCB, e.g. 'relative:<some_relative_path>' or '<some_absolute_path>'
        /// paths can be prefixed with `relative:` to make them relative to the project path.
        #[arg(long, value_parser = cli::parsers::FileReferenceParser::default(), value_name = "FILE_REFERENCE")]
        file: FileReference,
    },
    /// Remove a PCB from the project
    RemovePcb {
        /// The zero-based index of the PCB
        #[arg(long)]
        index: u16,
    },
    /// Assign a design variant to a PCB unit
    AssignVariantToUnit {
        /// PCB unit path
        #[arg(long, value_parser = clap::value_parser!(ObjectPath), value_name = "OBJECT_PATH")]
        unit: ObjectPath,

        /// Variant of the design
        #[arg(long, value_parser = clap::value_parser!(VariantName), value_name = "VARIANT_NAME")]
        variant: Option<VariantName>,
    },
    /// Refresh from design variants
    RefreshFromDesignVariants,
    /// Add a copy of a process, from its file, to the project
    AddProcess {
        /// The path of the process file, e.g. 'relative=<some_relative_path>' or '<some_absolute_path>'
        /// paths can be prefixed with `relative=` to make them relative to the project path.
        #[arg(long, value_parser = cli::parsers::FileReferenceParser::default(), value_name = "FILE_REFERENCE")]
        file: FileReference,
    },
    /// Remove a process from the project, its file is not deleted
    RemoveProcess {
        /// Process reference
        #[arg(long)]
        process: ProcessReference,
    },
    /// Update the project's copy of each process from its file
    RefreshProcesses,
    /// Assign a process to parts
    AssignProcessToParts {
        /// Process name
        #[arg(long)]
        process: ProcessReference,

        /// Operation
        #[arg(long)]
        operation: AddOrRemoveOperationArg,

        /// Manufacturer pattern (regexp)
        #[arg(long)]
        manufacturer: Regex,

        /// Manufacturer part number (regexp)
        #[arg(long)]
        mpn: Regex,
    },
    /// Create a phase
    CreatePhase {
        /// Process name
        #[arg(long)]
        process: ProcessReference,

        /// Phase reference (e.g. 'top_1')
        #[arg(long)]
        reference: Reference,

        /// Load-out source (e.g. 'load_out_1')
        #[arg(long)]
        load_out: LoadOutSource,

        /// PCB side
        #[arg(long)]
        pcb_side: PcbSideArg,
    },
    /// Assign placements to a phase
    AssignPlacementsToPhase {
        /// Phase reference (e.g. 'top_1')
        #[arg(long)]
        phase: Reference,

        /// Operation
        #[arg(long)]
        operation: SetOrClearOperationArg,

        /// Placements object path pattern (regexp)
        #[arg(long)]
        placements: Regex,
    },
    /// Assign feeder to load-out item
    AssignFeederToLoadOutItem {
        /// Phase reference (e.g. 'top_1')
        #[arg(long)]
        phase: Reference,

        /// Feeder reference (e.g. 'FEEDER_1')
        #[arg(long)]
        feeder_reference: Option<Reference>,

        /// Manufacturer pattern (regexp)
        #[arg(long)]
        manufacturer: Regex,

        /// Manufacturer part number (regexp)
        #[arg(long)]
        mpn: Regex,
    },
    /// Set placement ordering for a phase
    SetPlacementOrdering {
        /// Phase reference (e.g. 'top_1')
        #[arg(long)]
        phase: Reference,

        /// Orderings (e.g. 'PCB_UNIT:ASC,FEEDER_REFERENCE:ASC,REF_DES:ASC')
        #[arg(long, required = true, num_args = 0.., value_delimiter = ',', value_parser = cli::parsers::PlacementSortingItemParser::default())]
        placement_orderings: Vec<PlacementSortingItem>,
    },

    // FUTURE consider adding a command to allow the phase ordering to be changed, currently phase ordering is determined by the order of phase creation.
    /// Generate artifacts
    GenerateArtifacts {},
    /// Record phase operation
    RecordPhaseOperation {
        /// Phase reference (e.g. 'top_1')
        #[arg(long)]
        phase: Reference,

        /// Operation reference
        #[arg(long)]
        operation: Reference,

        /// The task to update
        #[arg(long)]
        task: Reference,

        /// The task action to apply
        #[arg(long)]
        action: TaskActionArg,
    },
    /// Record placements operation
    RecordPlacementsOperation {
        /// List of reference designators to apply the operation to
        #[arg(long, required = true, num_args = 1.., value_delimiter = ',')]
        object_path_patterns: Vec<Regex>,

        /// The completed operation to apply
        #[arg(long)]
        operation: PlacementOperationArg,
    },
    /// Reset operations
    ResetOperations {},
}

// FUTURE consider merging the AssignProcessToParts and AssignLoadOutToParts commands
//        consider making a group for the criteria args (manufacturer/mpn/etc).

#[derive(Error, Debug)]
pub enum EventError {
    #[error("Missing project name")]
    MissingProjectName,
    #[error("Missing command")]
    MissingCommand,
    #[error("Not a planner command, it uses the stores core")]
    NotAPlannerCommand,
}

impl TryFrom<Opts> for Event {
    type Error = EventError;

    fn try_from(opts: Opts) -> Result<Self, Self::Error> {
        match opts.command {
            ModeCommand::Pcb(pcb_args) => match pcb_args.command {
                PcbCommand::Create {
                    name,
                    units,
                    design,
                } => {
                    let unit_map = design
                        .into_iter()
                        .collect::<BTreeMap<_, _>>();

                    Ok(Event::CreatePcb {
                        name: name.to_string(),
                        units,
                        unit_map: Some(unit_map),
                        path: pcb_args.pcb_file.to_path_buf(),
                    })
                }
                PcbCommand::ConfigurePanelSizing {
                    edge_rails,
                    size,
                    design_sizing,
                    pcb_unit_position,
                } => {
                    let design_sizings = design_sizing
                        .into_iter()
                        .map(|args| {
                            (args.name, DesignSizing {
                                size: Vector2::new(args.size.x.to_f64().unwrap(), args.size.y.to_f64().unwrap()),
                                gerber_offset: Vector2::new(
                                    args.gerber_offset.x.to_f64().unwrap(),
                                    args.gerber_offset.y.to_f64().unwrap(),
                                ),
                                placement_offset: Vector2::new(
                                    args.placement_offset
                                        .x
                                        .to_f64()
                                        .unwrap(),
                                    args.placement_offset
                                        .y
                                        .to_f64()
                                        .unwrap(),
                                ),
                                origin: Vector2::new(args.origin.x.to_f64().unwrap(), args.origin.y.to_f64().unwrap()),
                            })
                        })
                        .collect::<HashMap<_, _>>();

                    Ok(Event::ApplyPartialPanelSizing {
                        path: pcb_args.pcb_file.to_path_buf(),
                        edge_rails: edge_rails.map(|edge_rails| Dimensions {
                            top: edge_rails.top.to_f64().unwrap(),
                            bottom: edge_rails.bottom.to_f64().unwrap(),
                            left: edge_rails.left.to_f64().unwrap(),
                            right: edge_rails.right.to_f64().unwrap(),
                        }),
                        size: size.map(|size| Vector2::new(size.x.to_f64().unwrap(), size.y.to_f64().unwrap())),
                        // TODO
                        fiducials: None,
                        design_sizings: Some(design_sizings),
                        pcb_unit_positionings: Some(
                            pcb_unit_position
                                .into_iter()
                                .map(|args| {
                                    (args.unit, PcbUnitPositioning {
                                        offset: Vector2::new(
                                            args.offset.x.to_f64().unwrap(),
                                            args.offset.y.to_f64().unwrap(),
                                        ),
                                        rotation: args.rotation,
                                    })
                                })
                                .collect::<HashMap<_, _>>(),
                        ),
                    })
                }
            },
            ModeCommand::Process(process_args) => {
                let path = process_args.process_file;
                let edit = |edit: ProcessEdit| {
                    Ok(Event::EditProcess {
                        path: path.clone(),
                        edit,
                    })
                };

                match process_args.command {
                    ProcessCommand::Create {
                        reference,
                        preset,
                    } => Ok(Event::CreateProcess {
                        path: path.clone(),
                        reference,
                        preset,
                    }),
                    ProcessCommand::SetReference {
                        reference,
                    } => edit(ProcessEdit::SetReference {
                        reference,
                    }),
                    ProcessCommand::AddOperation {
                        operation,
                    } => edit(ProcessEdit::AddOperation {
                        operation,
                    }),
                    ProcessCommand::RemoveOperation {
                        operation,
                    } => edit(ProcessEdit::RemoveOperation {
                        operation,
                    }),
                    ProcessCommand::AddTask {
                        operation,
                        task,
                        kind,
                    } => edit(ProcessEdit::AddTask {
                        operation,
                        task,
                        kind: kind.into(),
                    }),
                    ProcessCommand::RemoveTask {
                        operation,
                        task,
                    } => edit(ProcessEdit::RemoveTask {
                        operation,
                        task,
                    }),
                    ProcessCommand::AddRule {
                        rule,
                    } => edit(ProcessEdit::AddRule {
                        rule: Reference::from_raw(rule),
                    }),
                    ProcessCommand::RemoveRule {
                        rule,
                    } => edit(ProcessEdit::RemoveRule {
                        rule,
                    }),
                }
            }
            ModeCommand::Project(project_args) => match project_args.command {
                ProjectCommand::Create {
                    packages,
                    package_mappings,
                } => {
                    let name = project_args.project;
                    let directory = project_args.path.clone();

                    let path = build_project_file_path(&name, &directory);

                    Ok(Event::CreateProject {
                        name,
                        path,
                        packages,
                        package_mappings,
                    })
                }
                ProjectCommand::AddPcb {
                    file,
                } => Ok(Event::AddPcb {
                    pcb_file: file,
                }),
                ProjectCommand::RemovePcb {
                    index,
                } => Ok(Event::RemovePcb {
                    index,
                }),
                ProjectCommand::AssignVariantToUnit {
                    unit,
                    variant,
                } => Ok(Event::AssignVariantToUnit {
                    unit,
                    variant,
                }),
                ProjectCommand::RefreshFromDesignVariants => Ok(Event::RefreshFromDesignVariants),
                ProjectCommand::AddProcess {
                    file,
                } => Ok(Event::AddProcess {
                    process_file: file,
                }),
                ProjectCommand::RemoveProcess {
                    process,
                } => Ok(Event::RemoveProcess {
                    process_reference: process,
                }),
                ProjectCommand::RefreshProcesses => Ok(Event::RefreshProcesses),
                ProjectCommand::AssignProcessToParts {
                    process,
                    operation,
                    manufacturer,
                    mpn,
                } => Ok(Event::AssignProcessToParts {
                    process,
                    operation: operation.into(),
                    manufacturer,
                    mpn,
                }),
                ProjectCommand::CreatePhase {
                    process,
                    reference,
                    load_out,
                    pcb_side,
                } => Ok(Event::CreatePhase {
                    process,
                    reference,
                    load_out,
                    pcb_side: pcb_side.into(),
                }),
                ProjectCommand::AssignPlacementsToPhase {
                    phase,
                    operation,
                    placements,
                } => Ok(Event::AssignPlacementsToPhase {
                    phase,
                    operation: operation.into(),
                    placements,
                }),
                ProjectCommand::SetPlacementOrdering {
                    phase,
                    placement_orderings,
                } => Ok(Event::SetPlacementOrdering {
                    phase,
                    placement_orderings,
                }),
                ProjectCommand::GenerateArtifacts {} => Ok(Event::GenerateArtifacts),
                ProjectCommand::AssignFeederToLoadOutItem {
                    phase,
                    feeder_reference,
                    manufacturer,
                    mpn,
                } => Ok(Event::AssignFeederToLoadOutItem {
                    phase,
                    feeder_reference,
                    manufacturer,
                    mpn,
                }),
                ProjectCommand::RecordPhaseOperation {
                    phase,
                    operation,
                    task,
                    action,
                } => Ok(Event::RecordPhaseOperation {
                    phase,
                    operation: operation.into(),
                    task: task.into(),
                    action: action.into(),
                }),
                ProjectCommand::RecordPlacementsOperation {
                    object_path_patterns,
                    operation,
                } => Ok(Event::RecordPlacementsOperation {
                    object_path_patterns,
                    operation: operation.into(),
                }),
                ProjectCommand::ResetOperations {} => Ok(Event::ResetOperations {}),
            },
            ModeCommand::Parts(_) | ModeCommand::Table(_) => Err(EventError::NotAPlannerCommand),
        }
    }
}

pub fn build_project_file_path(name: &str, directory: &Path) -> PathBuf {
    let mut project_file_path: PathBuf = PathBuf::from(directory);
    project_file_path.push(format!("project-{}.mpnp.json", name));
    project_file_path
}
