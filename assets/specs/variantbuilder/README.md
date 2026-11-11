# Variant Builder — Requirement Specifications

The Variant Builder turns a design's EDA placements into an assembly variant's placements, and its BOM, using the
user's parts, part mappings, substitutions, assembly rules and load-out. It has one core, `planning/variantbuilder_app`,
used by its CLI, `planning/variantbuilder_cli`, and, as the mission
[`../../missions/variant-builder.md`](../../missions/variant-builder.md) goes on, by the planner's GUI.

The planner's [principles and conventions](../planner/README.md) apply here too: requirement IDs, statuses, acceptance
criteria, logging (`LOG`) and the stores service (`STORE`).

| File | Area | ID prefix |
|---|---|---|
| [core/01-variant-builders.md](core/01-variant-builders.md) | A variant builder's file: creating, opening, configuring and building it | `VARB` |
| [cli/01-commands.md](cli/01-commands.md) | The CLI's `create`, `configure`, `build` and `create-assembly-rules` commands | `VARBCLI` |

The planner's GUI's design variant tabs are specified with the planner's GUI, in
[`../planner/gui/13-variant-builders.md`](../planner/gui/13-variant-builders.md) (`VBGUI`).

## Glossary

| Term | Meaning |
|---|---|
| **Variant builder** | A file, `<design name>_<variant name>.variant.json`, that says which variant to build, from which data sources, and where its placements and BOM are written. |
| **Design variant** | What the GUI calls a variant builder, as the user sees it: a variant of a design. |
| **Variant** | The placements of a design to assemble, named, for example "`default`", and optionally limited to a list of ref-des. |
| **Global substitutions** | Substitutions shared by designs, applied after the design's own, its **design substitutions**. |

## Change log

| Date | Change |
|---|---|
| 2026-11-05 | A variant builder is a file, `<name>.variant.json`, which the core creates, opens, configures and builds from, through the stores service (`VARB-1` to `VARB-6`), so that a variant is defined once, rather than with every build's arguments. |
| 2026-11-05 | The CLI creates, configures and builds a variant builder's file: `variantbuilder_cli create --file <file>`, refusing to replace one without `--overwrite`, `configure`, with the arguments `build` took before, each optional, and `build --file <file>`, which no longer takes them (`VARBCLI-1` to `VARBCLI-3`). The core no longer builds without a file, and an unset BOM is written to `<name>_bom.csv` (`VARB-5`). |
| 2026-11-05 | The core's view says, for each variant builder, whether an event for it is being processed, why its last one failed, and whether its variant was built (`VARB-7`), which the planner's GUI shows (`VBGUI`). A path is kept relative to the variant builder's folder by the core's `stored_path`, which the CLI and the GUI share. |
| 2026-11-05 | A variant builder's file has a design name and a variant name, set only as it's created, the design's named after its placements unless it's named, and its fields are renamed and grouped: `substitutions` is split into `global_substitutions` and `design_substitutions`, the design's applied first, `variant` into `variant_name` and `ref_des_list`, and `ref_des_exclude_list` and `ref_des_disable_list` are renamed `ref_des_exclusion_list` and `ref_des_no_place_list` (`VARB-1`, `VARB-2`, `VARB-5`). A new variant's name is "`default`". The CLI's options are renamed to match, `create` takes `configure`'s options, `--design-name` and `--variant-name`, and `configure` no longer takes `--name` (`VARBCLI-1`, `VARBCLI-2`). Assembly rules are created, with none, and the variant builder's set to them (`VARB-8`, `VARBCLI-4`). A file written before isn't read the same: its renamed fields are read as new. The core gives the order the substitutions are applied in, which the GUI shows (`VARB-5`). A list of load-outs, one for each machine, is a target (`VARB-1`). |
| 2026-11-05 | The core gives each substitution's source, `SubstitutionsSource::Design` or `Global`, with the order they're applied in, which the GUI shows (`VARB-5`). |
| 2026-11-05 | The core says where a variant's placements and BOM are written, and the path of each data source, so a front end can show them, as the planner's GUI does in a design variant's panels (`VARB-9`). |
| 2026-11-09 | A variant builder's BOM has a format, `bom_format`, `Standard`, the default, with headers, its ref-des, manufacturer, MPN and quantity, or `JlcPcba`, for JLCPCB's assembly service, as the BOM was before. A file written before is read as `Standard`, so its BOM changes format until `JlcPcba` is chosen. The CLI's `configure` and `create` set it with `--bom-format standard` or `jlc-pcba` (`VARB-1`, `VARB-10`, `VARBCLI-2`). |
| 2026-11-09 | The BOM leaves out the placements in the no-place list: they aren't in an item's ref-des, nor counted in its quantity, and a part with none placed isn't in the BOM, as they aren't bought or assembled (`VARB-10`, `ISSUE-28` fixed). |
| 2026-11-11 | BOM items are confirmed, and unconfirmed, by their ref-des sets, in any order, the confirmations kept in the variant builder's file, `bom_confirmations`, each an item's ref-des set, manufacturer, MPN and quantity; building keeps only those that exactly match an item of the new BOM. The core's view has the BOM, opened with `OpenBom`, watched, each row's item and status worked out once by the core, a JLC PCBA BOM's parts taken from the variant's placements. The CLI's `bom list`, `bom confirm` and `bom unconfirm` (`VARB-1`, `VARB-5`, `VARB-11`, `VARB-12`, `VARBCLI-5`). |
| 2026-11-11 | The BOM, and the placements read with it, aren't watched, as they're outputs: the BOM's read again once building succeeds. Configuring no longer reads it, which failed when its format changed, the file still in the format it was built in; the BOM's view says the format it was read in, for a front end to compare with the file's (`VARB-4`, `VARB-12`). |
| 2026-11-11 | A BOM in sync with the build: each build has an ID, `build_id`, one more each build, written before its outputs, and a build that succeeds sets `bom_consolidation_build_id` to it as it consolidates the confirmations, so a build that fails, such as on a full disk, leaves the confirmations, and the BOM's out of sync until a build succeeds. The core knows it from the file it wrote, reading nothing; the BOM's view is then `BomState::OutOfSync`, its table not read, as it may be partial, and confirming is refused, "`BOM out of sync with the build.`". Building now always writes the file, twice. The CLI's `bom list` prints nothing and fails, so a tool doesn't use the BOM (`VARB-1`, `VARB-5`, `VARB-11`, `VARB-12`, `VARB-13`, `VARBCLI-5`). |
