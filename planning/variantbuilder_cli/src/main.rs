use std::path::Path;
use std::sync::Arc;

use anyhow::bail;
use clap::Parser;
use cli;
use crossbeam_channel::unbounded;
use tracing::trace;
use variantbuilder_app::{BomConfirmation, BomState, Effect, Event, VariantBuilderError};

use crate::core::Core;
use crate::opts::Opts;

mod core;
mod opts;

fn main() -> anyhow::Result<()> {
    let args = argfile::expand_args(argfile::parse_fromfile, argfile::PREFIX).unwrap();

    let opts = Opts::parse_from(args);

    cli::tracing::configure_tracing(opts.trace.clone(), opts.verbose.clone())?;

    let bom_to_list = opts.bom_to_list();
    let event = opts.event(&std::env::current_dir()?);

    let core = core::new();
    run_loop(&core, event)?;

    if let Some(path) = bom_to_list {
        print!("{}", bom_csv(&core, &path)?);
    }

    Ok(())
}

/// The BOM's items, as CSV, each value quoted, with its status, whatever the BOM's format (`VARBCLI-5`).
fn bom_csv(core: &Core, path: &Path) -> anyhow::Result<String> {
    let bom = match core.view().boms.remove(path) {
        Some(BomState::Loaded(bom)) => bom,
        Some(BomState::NotFound {
            source,
        }) => bail!("Data source not found. source: '{}'", source),
        // `VARB-13`, an error, so a tool doesn't use a BOM that may be partial.
        Some(BomState::OutOfSync {
            build_id,
            bom_consolidation_build_id,
            ..
        }) => bail!(VariantBuilderError::BomOutOfSync {
            path: path.to_path_buf(),
            build_id,
            bom_consolidation_build_id,
        }),
        None => bail!("BOM not read. path: '{}'", path.display()),
    };

    let quoted = |values: &[String]| {
        values
            .iter()
            .map(|value| format!("\"{}\"", value.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(",")
            + "\n"
    };
    let mut csv = quoted(&["RefDesSet", "Manufacturer", "Mpn", "Quantity", "Status"].map(String::from));
    for row in bom.rows {
        let status = match row.confirmation {
            BomConfirmation::Confirmed => "Confirmed",
            BomConfirmation::Unconfirmed => "Unconfirmed",
        };
        csv += &quoted(&[
            row.item.ref_des_set.to_string(),
            row.item.manufacturer,
            row.item.mpn,
            row.item.quantity.to_string(),
            status.to_string(),
        ]);
    }
    Ok(csv)
}

fn run_loop(core: &Core, event: Event) -> Result<(), anyhow::Error> {
    let (tx, rx) = unbounded::<Effect>();

    core::update(&core, event, &Arc::new(tx))?;

    while let Ok(effect) = rx.recv() {
        trace!("run_loop. effect: {:?}", effect);
        match effect {
            _render @ Effect::Render(_) => {
                let view = core.view();

                if let Some(error) = view.error {
                    bail!(error)
                }
            }
            // done by `core::process_effect`, before the effect would be sent here.
            Effect::Stores(_) => {}
        }
    }
    Ok(())
}
