//! A variant's BOM, as the Variant Builder core shows it, each item's status worked out by the core, with a checkbox to
//! confirm it, its rows selected to confirm or unconfirm them together (`VBGUI-12`, `VBGUI-19`).

use std::cell::Cell;
use std::collections::BTreeSet;

use egui::{Color32, Label, RichText, Sense, Ui};
use egui_deferred_table::{
    Action, AxisParameters, CellIndex, DeferredTable, DeferredTableDataSource, DeferredTableRenderer, TableDimensions,
};
use egui_i18n::tr;
use stores_app::Cell as TableCell;
use variantbuilder_app::{BomConfirmation, BomView};

use crate::data_sources::table::{STATUS_GLYPH, STATUS_HEADER, field_name};
use crate::forms::NamedResponse;
use crate::ui_components::table_columns::{build_table_settings, deferred_table_columns, table_id};

/// The columns shown before the BOM's own: the status, then the checkbox.
const LEADING_COLUMNS: usize = 2;

/// What the user did to the table in a frame.
#[derive(Debug, Default)]
pub struct BomTableResponse {
    /// The rows selected, if the user changed them.
    pub selection: Option<BTreeSet<usize>>,
    /// The row of the cell clicked, last, such as to locate its placements (`VBGUI-18`).
    pub clicked: Option<usize>,
    /// The row whose checkbox was clicked, and what it's to be.
    pub toggled: Option<(usize, BomConfirmation)>,
}

/// The view the core gave, borrowed, not copied, for the frame.
struct BomDataSource<'a> {
    bom: &'a BomView,
}

impl DeferredTableDataSource for BomDataSource<'_> {
    fn get_dimensions(&self) -> TableDimensions {
        TableDimensions {
            row_count: self.bom.rows.len(),
            column_count: LEADING_COLUMNS + self.bom.table.columns.len(),
        }
    }
}

/// Notes the checkbox clicked, as a cell is drawn with `&self`.
struct BomRenderer {
    toggled: Cell<Option<(usize, BomConfirmation)>>,
}

impl DeferredTableRenderer<BomDataSource<'_>> for BomRenderer {
    fn render_cell(&self, ui: &mut Ui, cell_index: CellIndex, source: &BomDataSource<'_>) {
        let Some(row) = source.bom.rows.get(cell_index.row) else {
            return;
        };
        match cell_index.column {
            0 => show_status(ui, row.confirmation),
            1 => {
                let mut checked = row.confirmation == BomConfirmation::Confirmed;
                // not translated with the set as an argument, which would isolate it, so it's named as it's shown.
                let label = format!("{}: {}", tr!("bom-column-confirmed"), row.item.ref_des_set);
                if ui
                    .checkbox(&mut checked, "")
                    .named(label)
                    .changed()
                {
                    let confirmation = match checked {
                        true => BomConfirmation::Confirmed,
                        false => BomConfirmation::Unconfirmed,
                    };
                    self.toggled
                        .set(Some((cell_index.row, confirmation)));
                }
            }
            column => {
                let Some(column) = source
                    .bom
                    .table
                    .columns
                    .get(column - LEADING_COLUMNS)
                else {
                    return;
                };
                match source
                    .bom
                    .table
                    .table
                    .cell(cell_index.row, &column.value)
                {
                    TableCell::Text(text) => {
                        ui.label(text.as_ref());
                    }
                    TableCell::Pattern(pattern) => {
                        ui.label(pattern.text());
                    }
                }
            }
        }
    }
}

/// An item's status, the core's: a green circle, saying it's confirmed when hovered, or a red one, saying it's
/// unconfirmed, the only problem an item has so far (`VBGUI-19`).
fn show_status(ui: &mut Ui, confirmation: BomConfirmation) {
    let (color, text) = match confirmation {
        BomConfirmation::Confirmed => (
            match ui.visuals().dark_mode {
                true => Color32::LIGHT_GREEN,
                false => Color32::DARK_GREEN,
            },
            tr!("bom-status-confirmed"),
        ),
        BomConfirmation::Unconfirmed => (ui.visuals().error_fg_color, tr!("bom-status-unconfirmed")),
    };
    // a glyph, not text, so it can't be selected.
    ui.add(Label::new(RichText::new(STATUS_GLYPH).color(color)).selectable(false));
    ui.interact(ui.max_rect(), ui.id().with("hover"), Sense::hover())
        .on_hover_text(text);
}

/// Shows the BOM's table, taking all the space left, the status and the checkbox first, then the BOM's columns, as wide
/// as their fields' values usually are (`FORM-15`), its rows selected as `selected` says, and says what the user did.
pub fn show_bom_table(ui: &mut Ui, id: egui::Id, bom: &BomView, selected: &BTreeSet<usize>) -> BomTableResponse {
    let leading = [
        AxisParameters::default()
            .default_dimension(30.0)
            .resizable(false)
            .name(STATUS_HEADER.to_string()),
        AxisParameters::default()
            .default_dimension(80.0)
            .resizable(false)
            .name(tr!("bom-column-confirmed")),
    ];
    let fields: Vec<String> = bom
        .table
        .columns
        .iter()
        .map(field_name)
        .collect();
    let settings = build_table_settings(fields.iter().map(String::as_str), |_| None);
    let column_parameters: Vec<AxisParameters> = leading
        .into_iter()
        .chain(deferred_table_columns(
            ui,
            bom.table
                .columns
                .iter()
                .map(|column| column.name.clone())
                .zip(settings),
        ))
        .collect();

    // the table changes the selection it's given, which the tab keeps, so it's changed by the tab's command.
    let mut selection = selected.clone();
    let table = DeferredTable::new(table_id(id, &column_parameters))
        .min_size((100.0, 100.0).into())
        .column_parameters(&column_parameters)
        .select_rows_on_cell_click()
        .row_selection(&mut selection);

    let mut source = BomDataSource {
        bom,
    };
    let mut renderer = BomRenderer {
        toggled: Cell::new(None),
    };
    let (_response, actions) = table.show(ui, &mut source, &mut renderer);

    let mut response = BomTableResponse {
        toggled: renderer.toggled.take(),
        ..BomTableResponse::default()
    };
    for action in actions {
        match action {
            Action::RowSelectionChanged {
                selection,
            } => response.selection = Some(selection),
            Action::CellClicked(cell_index) => response.clicked = Some(cell_index.row),
            _ => {}
        }
    }
    response
}
