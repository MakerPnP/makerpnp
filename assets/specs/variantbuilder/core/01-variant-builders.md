# Core 01 — Variant builders

A variant builder is a file that defines a variant, and the data sources it's built from, so that the user defines it
once, changes it a little at a time, and builds it again, from the CLI or the GUI, rather than giving every argument to
every build. The core reads and writes it through the stores service, as a document (`STORE-10`), and does no IO itself
(`STORE-7`).

**VARB-1 — A variant builder's file.** *Confirmed.* A variant builder MUST be a JSON file, `<name>.variant.json`, named
`<design name>_<variant name>.variant.json` when a front end names it (`VARB-2`), with these fields, in the groups the
GUI shows them in (`VBGUI-2`):

| Field | What | When it's new |
|---|---|---|
| `design_name` | The design's name, set as it's created (`VARB-2`). | Empty |
| `variant_name` | The variant's name, set as it's created (`VARB-2`). | "`default`" |
| `eda_tool` | The EDA tool whose placements are read: `DipTrace`, `KiCad` or `EasyEda`. | None |
| `placements` | The EDA placements file, one of the EDA tool's extensions: `.csv` for each, so far. | None |
| `parts` | The parts data source. | None |
| `part_mappings` | The part mappings data source. | None |
| `global_substitutions` | The substitutions data sources shared by designs, applied in order, after the design's. | None |
| `load_out` | The load-out data source. | None |
| `assembly_rules` | The assembly rules data source. | None |
| `design_substitutions` | The design's own substitutions data sources, applied in order, first. | None |
| `ref_des_list` | The ref-des the variant is limited to, or all if it's empty. | All |
| `ref_des_exclusion_list` | The ref-des left out of the variant, such as test pads and fiducials. | None |
| `ref_des_no_place_list` | The ref-des in the variant that aren't placed, such as do-not-fit parts. | None |
| `output_placements` | The variant's placements file. | None, see `VARB-5` |
| `output_bom` | The variant's BOM file. | None, see `VARB-5` |
| `bom_format` | The BOM's format: `Standard` or `JlcPcba` (`VARB-10`). | `Standard` |
| `bom_confirmations` | The BOM items the user confirmed, each its ref-des set, sorted, its manufacturer, MPN and quantity (`VARB-11`). | None |
| `build_id` | The last build's ID, one more each build, whether it succeeded or not (`VARB-13`). | 0 |
| `bom_consolidation_build_id` | The ID of the last build that succeeded, and that the confirmations were consolidated with (`VARB-13`). | 0 |

A field that's left out of the file MUST be read as it is when it's new, so the file can be written by hand. A data
source or output is a path, and a relative path MUST be relative to the variant builder's folder, so the folder can be
moved with its files. Nothing uses the design name yet, and the variant name only names the assembly variant in the
build's log.

*Target*: a variant builder has a list of load-outs, `load_outs`, rather than one, as a job can use two or more
pick-and-place machines, each with its own load-out, and the variant MUST prefer the parts already in any of the
machines, so the operator changes as few feeders as possible.

**VARB-2 — Creating a variant builder.** *Confirmed.* Creating a variant builder (`Create`) MUST write a new one's file,
by the stores service (`STORE-10`), with the design name, the variant name, and the changes (`VARB-4`) it's created
with, and the variant builder MUST then be open (`VARB-3`). A design name not given MUST be the placements file's
name, without its extension, and a variant name not given MUST be "`default`". The design name and variant name are set
only as it's created: no change sets them. Unless asked to overwrite it, the core MUST first have the stores service
read the file, and if there is one, MUST refuse with "`Variant builder exists already. path: '<path>'`", and write
nothing. Once the file is written, the core MUST log "`Created variant builder. path: '<path>'`". A file that can't be
written MUST say why, and the variant builder isn't created. *Target*: the file is read, then written, so a file made
between the two is overwritten, as the stores service has no way yet to write a document only if there isn't one.

**VARB-3 — Opening a variant builder.** *Confirmed.* Opening a variant builder (`Open`) MUST have the stores service
read its file, and the core's view MUST then have it, by its path, with what its file says, and the file's revision
(`STORE-8`). Once it's read, the core MUST log "`Opened variant builder. path: '<path>', revision: '<revision>'`". A
file that doesn't exist MUST say "`Variant builder not found. path: '<path>'`", and one that isn't a variant builder
MUST say "`Invalid variant builder. path: '<path>', cause: '<cause>'`", and neither is opened.

**VARB-4 — Configuring a variant builder.** *Confirmed.* Configuring a variant builder (`Configure`) MUST make the
changes asked for to its file, each setting one field (`VARB-1`), or clearing it, and keep the fields not named. The
core MUST have the stores service read the file, make the changes, and have the service write it, so a change made by
anyone since it was opened is kept. Once it's written, the core MUST log
"`Configured variant builder. path: '<path>', change_count: <n>`", and if the variant builder is open, its view MUST be
updated. A file that doesn't exist, or isn't a variant builder, MUST say so as `VARB-3` does, and nothing is written.
*Target*: the file is read, then written, so a change made by anyone between the two is lost.

**VARB-5 — Building a variant.** *Confirmed.* Building a variant builder's variant (`Build`) MUST have the stores
service read its file, then build the variant from it (`STORE-14`), with each relative path relative to the file's
folder (`VARB-1`). The EDA tool, the placements, the parts and the part mappings MUST be set, and if any isn't, the
core MUST refuse with "`Variant builder incomplete. path: '<path>', missing: [<fields>]`", naming each field that isn't
set, before reading any data source. The design's substitutions MUST be applied before the global ones, so that where
both apply, the design's is applied, each list in its order; the core gives this order to the front ends, with each
substitution's source, "`Design`" or "`Global`", which they show (`VBGUI-7`). An output that isn't set MUST be the
variant builder's name, with
`_placements.csv` or `_bom.csv`, in its folder, so `job1.variant.json` writes `job1_placements.csv` and `job1_bom.csv`.
Once the file is read, and it's complete, the core MUST have the stores service write it with the next build's ID
(`VARB-13`), before any output, and log "`Building variant. path: '<path>', build_id: <n>`", then build as `STORE-14`
says, then log "`Built variant. path: '<path>'`" once its files are written. Only once the build succeeds, the BOM
confirmations MUST be consolidated with the new BOM: those that exactly match an item of it, its ref-des set,
manufacturer, MPN and quantity, are kept, the rest dropped for good, as the user is to check them again (`VARB-11`),
and the core MUST log "`Kept BOM confirmations. path: '<path>', kept: <n>, dropped: <n>`", having the stores service
write the file with them and the consolidation's build ID, and update its view if it's open. A build that fails MUST
leave the confirmations as they were, and the core MUST give its view of the file as it was last written, with the
build's ID. If the BOM is open (`VARB-12`), it MUST be read again once the build succeeds, and MUST NOT be read if it
fails.

**VARB-6 — The core's logs.** *Confirmed.* The core MUST log each event it receives, at debug level, as
"`Received event. event: <event>`" (`LOG-1`), and why it refused one, as "`Event failed. error: <error>`" (`LOG-2`).

**VARB-7 — A variant builder's status.** *Confirmed.* The core's view MUST say, for each variant builder it's been
asked about, by its path, whether an event for it is being processed, why the last one failed, if it did, until the
next, and whether its variant was built, until it's created, opened or configured again, so that each front end, and
each of its views of the variant builder, shows them.

**VARB-8 — Creating assembly rules.** *Confirmed.* Creating assembly rules for a variant builder
(`CreateAssemblyRules`) MUST have the stores service read the variant builder's file, then write a new assembly rules
file, with the header "`RefDes`", "`Manufacturer`", "`Mpn`" and no rules, then set the variant builder's assembly rules
to it (`VARB-4`). Its path is relative to the variant builder's folder, or absolute (`VARB-1`). If there's a file
there, the core MUST refuse with "`Assembly rules exist already. path: '<path>'`", and change nothing. A variant
builder that doesn't exist, or isn't one, MUST say so as `VARB-3` does, and nothing is written. Once the variant
builder is written, the core MUST log
"`Created assembly rules. path: '<path>', assembly_rules: '<assembly rules>'`", and if it's open, its view MUST be
updated. *Target*: as for `VARB-2` and `VARB-4`, the files are read, then written.

**VARB-9 — Where a variant's outputs are.** *Confirmed.* The core MUST say where a variant builder's variant's
placements and BOM are written, as building writes them (`VARB-5`), so a front end can show them, and the path of each
data source, relative to the variant builder's folder, unless it's absolute (`VARB-1`), so the front ends don't each
work them out. *Observed*: they're `VariantBuilderFile::outputs` and `source_path`, worked out from the paths alone,
reading no file, and building uses them.

**VARB-10 — The BOM's format.** *Confirmed.* Building MUST write the BOM in the variant builder's format
(`bom_format`, `VARB-1`), a row for each part the variant's placements are mapped to, in the order of the parts'
manufacturers and MPNs, each with the ref-des of its placements, in order, joined by "`, `", and how many there are,
placements mapped to no part being left out. Placements not placed, those in the no-place list (`ref_des_no_place_list`),
MUST be left out too, as they aren't bought or assembled: they aren't in a row's ref-des, nor counted in its quantity,
and a part with none placed has no row (`ISSUE-28`). A file with no format, such as one written before there were formats, is
read as `Standard`, as a new one's is, so its BOM, written in the JLC PCBA format before, is written in the standard
one until `JlcPcba` is chosen.

| Format | The GUI's name | What |
|---|---|---|
| `Standard` | "`Standard`" | With headers, "`RefDesSet`", "`Manufacturer`", "`Mpn`" and "`Quantity`". |
| `JlcPcba` | "`JLC PCBA`" | For JLCPCB's assembly service: without headers, the comment, "`<MPN> (<Manufacturer>)`", the designators, the footprint, the DipTrace placement's "`name`", or "`UNKNOWN`" for another EDA tool's, the JLCPCB part, the part's "`LCSC`" value, if it has one, and the quantity. |

Every value MUST be quoted, as the variant's placements' are.

**VARB-11 — Confirming BOM items.** *Confirmed.* The user MUST confirm each BOM item is right, and MAY unconfirm one
confirmed by mistake. A BOM item is its ref-des set, its manufacturer, its MPN and its quantity, a ref-des set being
the item's ref-des, sorted as the BOM sorts them (`VARB-10`), so "`R2, R1`" is the same set as "`R1, R2`". Confirming
items (`ConfirmBomItems`, with `BomConfirmation::Confirmed` or `Unconfirmed`, by their ref-des sets) MUST have the
stores service read the variant builder's file and its BOM, as `VARB-12` does, find each item in the BOM by its ref-des
set, and, if every one is found, keep each confirmed item in the file's `bom_confirmations`, or remove each unconfirmed
one, and have the service write the file. A ref-des set not in the BOM MUST refuse with
"`BOM item not found. ref_des_set: '<ref-des set>'`", and nothing is written. A BOM that isn't built MUST refuse with
"`Data source not found. source: '<source>'`", and one out of sync with the build (`VARB-13`) with
"`BOM out of sync with the build. path: '<path>', build_id: <n>, bom_consolidation_build_id: <n>`", and nothing is
written. Once it's written, the core MUST log
"`Confirmed BOM items. path: '<path>', ref_des_sets: [<ref-des sets>]`" or
"`Unconfirmed BOM items. path: '<path>', ref_des_sets: [<ref-des sets>]`", each set single-quoted, and update its
views of the variant builder and its BOM, if they're open. The confirmations are kept in the variant builder's file, not
the BOM, as building writes the BOM again (`VARB-5`). The placements not placed aren't in the BOM (`VARB-10`), so they
aren't confirmed.

**VARB-12 — The BOM's view.** *Confirmed.* Opening a variant builder's BOM (`OpenBom`) MUST have the stores service read
the variant builder's file, then its BOM as a table, in its format (`STORE-17`), and the core's view MUST then have, by
the variant builder's path, the BOM's table, as read, and each of its rows' items (`VARB-11`), and each item's status,
`BomConfirmation::Confirmed` if a confirmation exactly matches it, and `Unconfirmed` if not, worked out by the core once,
as the BOM is read, or the confirmations change, not by a front end, which only shows them. A standard BOM's rows have
each item's manufacturer and MPN. A JLC PCBA BOM's don't, as its comment can't be read back reliably, so the core MUST
also have the service read the variant's placements, and take each item's part from its ref-des' placements, refusing
with "`The BOM doesn't match the variant's placements. ref_des_set: '<ref-des set>'`" if one isn't there, or they're of
different parts. A BOM that isn't built MUST be in the view as not found, with its source, and is read once it's built.
A BOM out of sync with the build (`VARB-13`) MUST be in the view as out of sync, with its source and the file's two
build IDs, and its table MUST NOT be read, as it may be partial. The BOM, and the placements read with it, MUST NOT be
watched, as they're outputs: building writes them, and the BOM is read again only once building succeeds (`VARB-5`),
or a front end opens it, or confirms its items. Configuring MUST NOT read it, as it's as it was built until it's built
again, so the BOM's view says the format it was read in, and a front end compares it with the file's (`VARB-4`,
`VARB-10`). Once it's read, the core MUST log
"`Opened BOM. path: '<path>', revision: '<revision>', items: <n>, confirmed: <n>`", or, at warn level, one out of sync,
"`BOM out of sync with the build. path: '<path>', source: '<source>', build_id: <n>, bom_consolidation_build_id: <n>`".

**VARB-13 — A BOM in sync with the build.** *Confirmed.* A build can fail after it's written some of its outputs, such
as when the disk is full, leaving no BOM, or a partial one, which the confirmations don't match. So each build MUST have
an ID, the file's `build_id`, one more than the last, written before any output, whether the build then succeeds or
not, and a build that succeeds MUST set `bom_consolidation_build_id` to it as it consolidates the confirmations with
its BOM (`VARB-5`). The BOM, and its confirmations, MUST be out of sync with the build while the two differ, until a
build succeeds, and the core MUST work it out, from the file, not a front end: a front end says so, and that the user
is to build again, rather than show the BOM's items (`VBGUI-19`), and nothing confirms them (`VARB-11`). After a build
that fails, the core MUST know it from the file it wrote, reading nothing (`VARB-12`). A file written before there were
build IDs has both 0, so it's in sync.

## Acceptance criteria

- `planning/variantbuilder_app/tests/variant_builders.rs`, with no files, answers the operations the core asks for, and
  checks:
  - creating a variant builder reads the file, finds none, writes a new one's, as `VARB-1` says, and opens it, and that
    one with a file already isn't created, and nothing is written, unless asked to overwrite it (`VARB-2`);
  - a new variant builder has the names and changes it's created with, its design named after its placements' file
    unless it's named, and its file is named after its design and variant (`VARB-2`);
  - opening a variant builder reads its file, and the view has what it says and its revision, and that one that doesn't
    exist, or isn't a variant builder, isn't opened, and says why (`VARB-3`);
  - a file with fields left out is read as a new one's, one with no build IDs being in sync (`VARB-1`, `VARB-13`);
  - configuring a variant builder reads its file, writes it with the changes, keeping the rest, and updates the view
    of one that's open (`VARB-4`);
  - building reads the file, then each data source relative to the file's folder, and writes the placements and BOM
    files named after the variant builder, unless they're set (`VARB-5`, `STORE-14`);
  - building one that isn't complete names each field missing, and reads no data source (`VARB-5`);
  - building reads the design's substitutions before the global ones, and the order the core gives is the design's,
    then the global ones, each in its list's order, with its source (`VARB-5`);
  - a variant builder's status says it was built, until it's configured, and why its last event failed (`VARB-7`);
  - creating assembly rules writes a file with none, and sets the variant builder's to it, and that an existing file
    isn't replaced, and nothing is written for a variant builder that doesn't exist (`VARB-8`);
  - the outputs are those set, relative to the file's folder, or else named after the variant builder, in its folder,
    and a data source's path is relative to the file's folder (`VARB-9`);
  - building writes the BOM in the standard format, by default, and in the JLC PCBA format when it's chosen, a file
    with no format being read as `Standard` (`VARB-1`, `VARB-10`).
- `planning/variantbuilder_app/tests/boms.rs`, with no files, checks:
  - opening a standard BOM reads the file, then the BOM's table, and each row's item and status, confirmed only if a
    confirmation exactly matches it, and watches nothing (`VARB-12`);
  - opening a JLC PCBA BOM takes each item's part from the variant's placements, and refuses a BOM that doesn't match
    them (`VARB-12`);
  - a BOM not built is not found, and is read once it's built, and configuring the BOM's format doesn't read it, the
    variant builder's view having the format configured, and the BOM's the format it was read in (`VARB-12`);
  - confirming items writes them to the file, by their ref-des sets in any order, and updates the BOM's statuses, and
    unconfirming removes them, and that an item not in the BOM is refused, and nothing written (`VARB-11`);
  - building keeps only the confirmations that exactly match an item of the new BOM (`VARB-5`, `VARB-11`);
  - building writes the file with the build's ID before the outputs, and with the consolidation's, the same, after
    them (`VARB-5`, `VARB-13`);
  - a build that fails, as the BOM can't be written, keeps the confirmations, and the BOM's out of sync, known from the
    file written, reading nothing, confirming is refused, and a build that then succeeds brings it back in sync
    (`VARB-11`, `VARB-13`);
  - opening a BOM out of sync with the build reads only the file (`VARB-12`, `VARB-13`).
- The CLI's tests check the core logs "`variantbuilder_app: Received event. event: Create {`",
  "`variantbuilder_app: Created variant builder. path: '`", "`variantbuilder_app: Received event. event: Build {`",
  "`variantbuilder_app::variant_builders: Building variant. path: '`" and "`variantbuilder_app: Built variant. path: '`", in order
  (`VARB-6`), see `VARBCLI`.
