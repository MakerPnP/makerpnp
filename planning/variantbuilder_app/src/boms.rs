//! A variant's BOM, as the core shows it: its table, as read, each row's item, and whether the user confirmed it
//! (`VARB-11`, `VARB-12`).
//!
//! An item's status is worked out once, as the BOM is read, or the confirmations change, so a front end only shows it.

use std::collections::{BTreeSet, HashMap};
use std::convert::Infallible;
use std::fmt::{Debug, Display, Formatter};
use std::path::Path;
use std::str::FromStr;

use pnp::part::Part;
use pnp::placement::{Placement, RefDes};
use stores_protocol::{
    BomFormat, RecordsKind, RecordsOf, Revision, Source, StoresOperation, StoresOutput, Table, TableKind, TableRecords,
};
use tracing::{info, warn};

use crate::variant_builders::{open, VariantBuilderError, VariantBuilderFile, VariantBuilderView};
use crate::Context;

/// A BOM item's ref-des, sorted as the BOM sorts them, so "`R2, R1`" is the same set as "`R1, R2`" (`VARB-11`).
#[derive(
    serde::Serialize,
    serde::Deserialize,
    Clone,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default
)]
#[serde(transparent)]
pub struct RefDesSet(BTreeSet<RefDes>);

impl RefDesSet {
    pub fn iter(&self) -> impl Iterator<Item = &RefDes> {
        self.0.iter()
    }
}

impl FromIterator<RefDes> for RefDesSet {
    fn from_iter<T: IntoIterator<Item = RefDes>>(iter: T) -> Self {
        Self(iter.into_iter().collect())
    }
}

/// The ref-des separated by commas, as the BOM joins them, each trimmed, an empty one left out.
impl FromStr for RefDesSet {
    type Err = Infallible;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Ok(text
            .split(',')
            .map(str::trim)
            .filter(|ref_des| !ref_des.is_empty())
            .map(RefDes::from)
            .collect())
    }
}

/// The ref-des joined by "`, `", as the BOM joins them (`VARB-10`).
impl Display for RefDesSet {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        let ref_des: Vec<String> = self
            .0
            .iter()
            .map(ToString::to_string)
            .collect();
        f.write_str(&ref_des.join(", "))
    }
}

/// A BOM item, as it's confirmed: a confirmation matches an item only if each of these is the same (`VARB-11`).
#[derive(
    serde::Serialize,
    serde::Deserialize,
    Clone,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash
)]
pub struct BomItem {
    pub ref_des_set: RefDesSet,
    pub manufacturer: String,
    pub mpn: String,
    pub quantity: usize,
}

impl BomItem {
    pub fn new(ref_des_set: RefDesSet, part: &Part, quantity: usize) -> Self {
        Self {
            ref_des_set,
            manufacturer: part.manufacturer.clone(),
            mpn: part.mpn.clone(),
            quantity,
        }
    }
}

/// Whether a BOM item is confirmed, or to be (`VARB-11`).
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum BomConfirmation {
    Confirmed,
    Unconfirmed,
}

/// A row of the BOM: its item, and whether it's confirmed.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct BomRow {
    pub item: BomItem,
    pub confirmation: BomConfirmation,
}

/// A variant builder's BOM, as read, at its revision, and each of its rows', in the table's order (`VARB-12`).
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq)]
pub struct BomView {
    /// Where it is, as the variant builder names it.
    pub source: Source,
    pub revision: Revision,
    pub format: BomFormat,
    /// The table, in its format, as the stores service read it, for a front end to show its columns.
    pub table: TableRecords,
    /// Each of the table's rows', in its order.
    pub rows: Vec<BomRow>,
}

impl BomView {
    /// How many of its items are confirmed.
    pub fn confirmed(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| row.confirmation == BomConfirmation::Confirmed)
            .count()
    }

    /// Each row's status, by the confirmations, worked out once, as they change.
    fn confirm(&mut self, confirmations: &BTreeSet<BomItem>) {
        for row in self.rows.iter_mut() {
            row.confirmation = confirmation(&row.item, confirmations);
        }
    }
}

/// Says how many rows there are, not what they are, as an event with the view is logged, and a BOM may be large.
impl Debug for BomView {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "BomView(<{} rows>, source: '{}', revision: {:?}, format: {:?})",
            self.rows.len(),
            self.source,
            self.revision.0,
            self.format
        )
    }
}

/// Whether a variant builder's BOM, and its confirmations, are of its last build, which succeeded (`VARB-13`).
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum BomSync {
    InSync,
    OutOfSync,
}

/// A variant builder's BOM, read, or not found, as its variant isn't built (`VARB-12`), or not read, as the last build
/// failed, so it may be partial (`VARB-13`).
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub enum BomState {
    NotFound {
        source: Source,
    },
    Loaded(BomView),
    OutOfSync {
        source: Source,
        build_id: u64,
        bom_consolidation_build_id: u64,
    },
}

impl BomState {
    /// The variant builder's BOM out of sync with the build, as the file says (`VARB-13`).
    pub fn out_of_sync(path: &Path, file: &VariantBuilderFile) -> Self {
        Self::OutOfSync {
            source: Source::File(file.outputs(path).bom),
            build_id: file.build_id,
            bom_consolidation_build_id: file.bom_consolidation_build_id,
        }
    }
}

/// A variant builder's file and BOM, as they were read, together (`VARB-12`).
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct BomRead {
    pub view: VariantBuilderView,
    pub bom: BomState,
}

fn confirmation(item: &BomItem, confirmations: &BTreeSet<BomItem>) -> BomConfirmation {
    match confirmations.contains(item) {
        true => BomConfirmation::Confirmed,
        false => BomConfirmation::Unconfirmed,
    }
}

/// Reads the variant builder's file, then its BOM as a table, in its format, and, for a JLC PCBA BOM, the variant's
/// placements, which have its items' parts (`VARB-12`), unless the BOM's out of sync with the build, as it may be
/// partial (`VARB-13`).
pub(crate) async fn read(ctx: &Context, path: &Path) -> Result<BomRead, VariantBuilderError> {
    let view = open(ctx, path).await?;
    if view.file.bom_sync() == BomSync::OutOfSync {
        return Ok(BomRead {
            bom: BomState::out_of_sync(path, &view.file),
            view,
        });
    }
    let outputs = view.file.outputs(path);
    let format = view.file.bom_format;
    let source = Source::File(outputs.bom);

    let table = read_table(
        ctx,
        TableKind::Bom {
            format,
        },
        &source,
    )
    .await?;
    let Some(table) = table else {
        return Ok(BomRead {
            view,
            bom: BomState::NotFound {
                source,
            },
        });
    };

    let placements = match format {
        BomFormat::Standard => None,
        BomFormat::JlcPcba => Some(read_placements(ctx, &Source::File(outputs.placements)).await?),
    };

    let items = items(&table.table, placements.as_deref())?;
    let mut bom = BomView {
        source,
        revision: table.revision.clone(),
        format,
        rows: items
            .into_iter()
            .map(|item| BomRow {
                item,
                confirmation: BomConfirmation::Unconfirmed,
            })
            .collect(),
        table,
    };
    bom.confirm(&view.file.bom_confirmations);

    Ok(BomRead {
        view,
        bom: BomState::Loaded(bom),
    })
}

/// Confirms, or unconfirms, the items, by their ref-des sets, in the BOM as it's read now, then writes the file, or, if
/// any isn't in the BOM, writes nothing (`VARB-11`).
pub(crate) async fn confirm(
    ctx: &Context,
    path: &Path,
    ref_des_sets: &[RefDesSet],
    confirmation: BomConfirmation,
) -> Result<BomRead, VariantBuilderError> {
    let BomRead {
        view,
        bom,
    } = read(ctx, path).await?;
    let mut bom = match bom {
        BomState::Loaded(bom) => bom,
        BomState::NotFound {
            source,
        } => {
            return Err(VariantBuilderError::BomNotFound {
                data_source: source,
            })
        }
        BomState::OutOfSync {
            build_id,
            bom_consolidation_build_id,
            ..
        } => {
            return Err(VariantBuilderError::BomOutOfSync {
                path: path.to_path_buf(),
                build_id,
                bom_consolidation_build_id,
            })
        }
    };

    let items = ref_des_sets
        .iter()
        .map(|ref_des_set| {
            bom.rows
                .iter()
                .find(|row| row.item.ref_des_set == *ref_des_set)
                .map(|row| row.item.clone())
                .ok_or_else(|| VariantBuilderError::BomItemNotFound {
                    ref_des_set: ref_des_set.clone(),
                })
        })
        .collect::<Result<Vec<_>, _>>()?;

    let mut file = view.file;
    for item in items {
        match confirmation {
            BomConfirmation::Confirmed => {
                file.bom_confirmations.insert(item);
            }
            // any confirmation of the ref-des set, so none is left to confirm it.
            BomConfirmation::Unconfirmed => file
                .bom_confirmations
                .retain(|confirmed| confirmed.ref_des_set != item.ref_des_set),
        }
    }
    let revision = crate::write_document(ctx, &path.to_path_buf(), file.contents()?).await?;
    bom.confirm(&file.bom_confirmations);
    Ok(BomRead {
        view: VariantBuilderView {
            file,
            revision,
        },
        bom: BomState::Loaded(bom),
    })
}

/// Logs the BOM read (`VARB-12`).
pub(crate) fn log_read(path: &Path, bom: &BomState) {
    match bom {
        BomState::Loaded(bom) => info!(
            "Opened BOM. path: '{}', revision: '{}', items: {}, confirmed: {}",
            path.display(),
            bom.revision.0,
            bom.rows.len(),
            bom.confirmed()
        ),
        BomState::NotFound {
            source,
        } => info!("BOM not found. path: '{}', source: '{}'", path.display(), source),
        BomState::OutOfSync {
            source,
            build_id,
            bom_consolidation_build_id,
        } => warn!(
            "BOM out of sync with the build. path: '{}', source: '{}', build_id: {}, bom_consolidation_build_id: {}",
            path.display(),
            source,
            build_id,
            bom_consolidation_build_id
        ),
    }
}

/// Each row's item: a standard BOM's rows have their parts, and a JLC PCBA BOM's are its placements' (`VARB-12`).
fn items(table: &Table, placements: Option<&[Placement]>) -> Result<Vec<BomItem>, VariantBuilderError> {
    match table {
        Table::StandardBom(rows) => Ok(rows
            .iter()
            .map(|row| {
                BomItem::new(
                    row.designators
                        .iter()
                        .cloned()
                        .collect(),
                    &row.part,
                    row.quantity,
                )
            })
            .collect()),
        Table::JlcPcbaBom(rows) => {
            let parts: HashMap<&RefDes, &Part> = placements
                .unwrap_or_default()
                .iter()
                .map(|placement| (&placement.ref_des, &placement.part))
                .collect();
            rows.iter()
                .map(|row| {
                    let ref_des_set: RefDesSet = row
                        .designators
                        .iter()
                        .cloned()
                        .collect();
                    let mismatch = || VariantBuilderError::BomMismatch {
                        ref_des_set: ref_des_set.clone(),
                    };
                    let row_parts = row
                        .designators
                        .iter()
                        .map(|ref_des| parts.get(ref_des).copied())
                        .collect::<Option<BTreeSet<&Part>>>()
                        .ok_or_else(mismatch)?;
                    let [part] = row_parts
                        .into_iter()
                        .collect::<Vec<_>>()[..]
                    else {
                        return Err(mismatch());
                    };
                    Ok(BomItem::new(ref_des_set.clone(), part, row.quantity))
                })
                .collect()
        }
        table => Err(format!("Unexpected table. table: {:?}", table).into()),
    }
}

async fn read_table(
    ctx: &Context,
    kind: TableKind,
    source: &Source,
) -> Result<Option<TableRecords>, VariantBuilderError> {
    match ctx
        .request_from_shell(StoresOperation::ReadTable {
            kind,
            source: source.clone(),
        })
        .await
    {
        StoresOutput::TableRead(result) => Ok(result?),
        output => Err(format!("Unexpected output. output: {:?}", output).into()),
    }
}

/// The variant's placements, which must exist, as the BOM does.
async fn read_placements(ctx: &Context, source: &Source) -> Result<Vec<Placement>, VariantBuilderError> {
    match crate::read_required(ctx, RecordsKind::Placements, source).await? {
        RecordsOf::Placements(placements) => Ok(placements),
        records => Err(format!("Unexpected records. records: {:?}", records.kind()).into()),
    }
}
