# Survey points

The point is the smallest durable object of the survey model and the one with the harshest scale
requirement. This document specifies its record, numbering and collision policies, the lock
invariant, the description key and point group rule grammars, the copy policies for copies inside a
document, between documents and through exchange formats, the one-million-point import, and the
acceptance tests for CB-SURV-001 to CB-SURV-014. The object types are listed in the
[domain model](domain-model.md), invalidation follows the [dependency chain](dependency-chain.md),
and display resolution is specified in [styles and labels](styles-and-labels.md).

Where a capability row in [survey](../product/capabilities/02-survey.md) and this document appear to
differ, the row fixes the scope and this document fixes the detail.

## 1. Terms

| Term | Meaning here |
|---|---|
| Record | The stored fields of one point. |
| Row | One record of an import file. |
| Raw description | The description as surveyed and stored on the point. |
| Full description | The description computed by description keys and shown in views, tables, labels and exports. |
| Display record | The resolved point style, label style, layer, symbol scale and rotation of one point. |
| Refusal | A per-point rejection of a write; the point stays unchanged and the rejection is reported. |
| Staging | The import-private table of decoded points before the transaction that publishes them. |

## 2. Point record

### Fields

```text
Point
  id              ObjectId                         128-bit, assigned at creation, never reused
  number          u32                              1..=4_294_967_295, unique in the document
  name            Option<Text>                     <= 256 bytes, not unique
  easting         f64                              meters in the document CRS, finite
  northing        f64                              meters in the document CRS, finite
  elevation       Option<f64>                      meters, finite
  raw_description Option<Text>                     <= 1024 bytes, trimmed at both ends
  locked          bool
  properties      Map<PropertyDefinitionId, Value>  typed values (CB-SURV-010)
  elevation_link  Option<ElevationLink>
  source          Option<PointSource>
```

```text
ElevationLink
  surface         ObjectId
  mode            once | linked
  status          current | stale | blocked
  surface_revision u64

PointSource
  document        Option<ObjectId>    None for a point created in this document
  point           Option<ObjectId>
  number          u32
  file_checksum   Option<CheckSum>
  line            Option<u32>
```

Derived data (never authored, recomputed by the presentation or rule pass): the full description and
the display record. Both are cached with the revision they were computed from and marked stale rather
than shown as current, as the domain model requires.

### Storage

Points are stored in `arc-doc` as chunked columnar blocks of 65 536 points, one block per column, so a
bulk import appends and a single edit rewrites one chunk rather than a collection. Description text
lives in a shared string table and the record holds a reference to it. The number index is a unique
ordered map; the planar index is the point index of `arc-geom` and is updated incrementally by
coordinate edits. Deletions are tombstones, compacted when the document is written. A concrete point
is addressed by identifier; selection sets, groups and views hold identifiers, never indexes.

### Cost budget

| Component | Bytes per point |
|---|---|
| Identifier | 16 |
| Number, presence flags | 9 |
| Easting, northing, elevation | 24 |
| Description reference | 8 |
| Number index entry | 24 |
| Planar index entry | 32 |
| Display record | 16, stored only when it differs from the document default |

A point with a 24-byte description therefore costs about 140 bytes before user properties. The
acceptance target is that one million such points add at most 160 MB to the uncompressed document
package and keep an identifier lookup, a number lookup and a radius query under 1 ms each
(PT-004).

### Invariants

- Numbers are unique in the document; identifiers are unique and never reused.
- Every stored coordinate is finite. A command that would write a non-finite coordinate is refused
  with `coordinate_not_finite` and writes nothing.
- A locked point is never modified by any command except the two lock commands (section 4).
- Coordinates are authored; a surface never writes a point elevation except through an elevation
  link.
- A deleted number becomes free. The journal keeps the deletion, so undo restores the point and its
  number.

### Elevation links

A point has at most one link to a surface, and the mode decides what happens after the first
assignment:

- `once` writes the surface elevation at the point, removes the link and reports the point.
- `linked` keeps the link. After a surface rebuild commits, a follow-up command writes the new
  elevation to every linked point that is unlocked and reports each change.

The follow-up is a command inside a transaction, not a side effect of regeneration, so it is
validated, journaled and undoable like any other change. A linked point whose elevation is already
correct is left alone and counted as unchanged. A locked point keeps its value, its link becomes
`blocked`, and the refusal is reported (section 4). Elevation links never cross documents
(section 7).

## 3. Numbering and collision policies

Number allocation and collision resolution are separate decisions. Allocation chooses the number of a
new point; the collision policy decides what happens when that number is already taken.

| Allocation | Rule | Commands |
|---|---|---|
| `highest_plus_one` | Highest number in use plus one; fails with `numbering_exhausted` when the highest in use is 4_294_967_295 | Default for creation |
| `start_value(n)` | `n`, then `n + 1` per created point | Creation and import with a start value |
| `first_gap` | Lowest free positive number | Renumbering only |
| `explicit` | The number carried by the row or given by the command | Import and copy |

| Collision policy | Behavior | Report counter |
|---|---|---|
| `fail` | The whole command is refused before anything is written; every colliding number is listed | `collisions` |
| `skip` | The row creates nothing; the existing point is untouched | `skipped` |
| `renumber` | The new point takes the next allocated number; `source.number` keeps the original | `renumbered` |
| `merge` | Non-empty incoming fields overwrite the existing point; blank incoming fields keep the existing values; user properties merge per property; `source` entries append (at most 16) | `merged` |
| `overwrite` | Authored fields are replaced as a set; the lock changes only when the format declares a lock column; history keeps the previous state | `overwritten` |

Rules that hold for every policy:

- No policy writes a locked point. A `merge` or `overwrite` candidate that is locked produces a
  refusal with `point_locked`, counted as `refused`, and the existing point keeps all its values.
- `renumber` never renumbers an existing point; it allocates for the incoming point.
- Duplicates inside one file resolve against the points created earlier in the same import, in file
  order, so a policy applies identically to existing and to same-file duplicates.
- Defaults: `fail` for renumbering, `skip` for import and for a copy between documents, and
  `renumber` for a copy inside one document, so a copy the user asked for is always created. The
  import dialog and the command parameter both expose the choice (CB-SURV-003).

## 4. Lock

The lock is an authored boolean and the strongest per-object invariant of the model. It is set and
cleared only by `point lock` and `point unlock`, which are recorded in history like any other change.

Refused on a locked point: every write to `number`, `name`, `easting`, `northing`, `elevation`,
`raw_description`, `properties` or `elevation_link`; deletion; renumbering; an elevation write from a
surface link; setting an existing link to another surface.

Allowed on a locked point: `point unlock`; group membership; description key application and
reapplication (they compute display values and the full description, which are derived, and write no
authored field); export, report and copy out of the document (the source is read, not written);
selection and inspection.

Reporting:

- A command that addresses one point fails with `point_locked` and writes nothing.
- A command that addresses many points applies to every unlocked point, counts each locked one as a
  refusal and continues. The result carries one entry per refusal with the point number, its
  identifier and the code `point_locked`. This is the default `on_locked = report`.
- `on_locked = abort` refuses the whole command, rolls the transaction back and lists every refusal;
  it is the way a caller asks for all-or-nothing semantics.
- Refusals are not failures of the transaction; the command succeeds with a refusal list, and the
  document reports how many points were left unchanged.
- A surface edit that would move a locked linked point commits the surface change, keeps the point
  unchanged, sets the link status to `blocked`, and reports the point. A later rebuild retries and
  reports again while the cause remains (CB-SURV-011, PT-050).

### Error codes used by point commands

| Code | Raised when | Effect |
|---|---|---|
| `point_locked` | A write would change a locked point | Refusal, point unchanged |
| `number_in_use` | A collision under the `fail` policy | Command refused, nothing written |
| `numbering_exhausted` | The allocator has no number left | Command refused |
| `coordinate_not_finite` | A coordinate is not finite | Command or row refused |
| `description_too_long` | A description exceeds 1024 bytes | Row rejected with its line number |
| `property_unknown` | A value names no property definition | Row rejected, no property written |
| `property_type_mismatch` | A value does not parse as the declared type | Row rejected, no property written |
| `group_cycle` | Nested groups form a cycle | Commit refused, cycle path named |
| `group_depth_exceeded` | Nesting exceeds eight groups | Commit refused |
| `rule_evaluation_failed` | A rule cannot be evaluated | Group marked failed, rule named |
| `key_pattern_duplicate` | Two rules of one set share a pattern | Set save refused, both rules named |
| `import_column_missing` | A mapped column is absent from a row | Row rejected with its line number |
| `import_row_malformed` | A field does not parse as its declared type | Row rejected with its line number |

## 5. Description keys

A description key set is an ordered list of rules. A rule matches a raw description and assigns
display values and a full description. Rules are evaluated at point creation, at import, and on
demand through `point description-keys reapply` (CB-SURV-009). Keys never write authored point
fields, so they are safe on locked points.

### Raw description grammar

The raw description is split into tokens by the document's description separators, which default to
the period character.

```text
raw_description := code ( separator parameter )*
code            := 1..=64 of A-Z a-z 0-9 _ -
parameter       := 0..=64 characters, no separator, trimmed
```

- The first token is the code; at most eight parameters follow. Further tokens are excess tokens: no
  rule matches the description, the point keeps the default display record and the raw description as
  its full description, and the reapply report counts the point as excess tokens.
- An empty token is an absent parameter.
- Matching of codes and text parameters is case-insensitive for ASCII letters; stored text keeps the
  case as entered.

### Rule record

```text
DescriptionKeyRule
  pattern         Text        glob over the code: * any run, ? one character, anchored
  parameters      [0..=8]ParameterSpec
  point_style     Option<StyleId>
  label_style     Option<StyleId>
  layer           Option<Text>          <= 255 bytes, checked by the layer naming rules
  symbol_scale    Option<f64>           0 < scale <= 1000, default 1
  rotation        Option<Rotation>
  full_description Option<Text>         template, <= 256 characters
  continue_fill   bool                  let later rules fill slots this rule leaves empty

ParameterSpec
  name            Text        unique in the rule, [a-z][a-z0-9_]{0,31}
  value_type      text | integer | real | length | angle | enumeration
  required        bool
  default         Option<Value>
  choices         [Text]      enumeration only, at most 64

Rotation
  source          fixed(angle) | parameter(name)
  offset          angle, radians
  convention      bearing | mathematical, defaulting from the document settings
```

### Matching and precedence

1. The sets of the document are consulted in their order; the first set that yields a match supplies
   the assignment and later sets are not consulted.
2. Inside a set, rules are consulted in order. A rule matches when its pattern matches the code and
   every required parameter parses. A present parameter that fails to parse makes that rule
   not match; an absent parameter uses its default when it is not required. A rule without defaults
   for an absent optional parameter leaves the corresponding assignment unset.
3. A matching rule with `continue_fill` supplies its non-empty slots and evaluation continues with
   later rules, which may fill the remaining slots. At most four rules contribute to one point.
4. The full description is formatted from the contributing rule's template. An unknown field is a
   validation error at save, so a formatting failure at evaluation can only come from a missing
   value; a missing value renders as empty text and is reported once per reapply.
5. Output is capped at 1024 bytes; longer output is truncated at a character boundary and counted in
   the report.
6. Rotation resolves to radians in the document's angle convention, normalized to `[0, 2*pi)`, and is
   a display value: it rotates the point marker and, when the label style allows, its label. It never
   changes coordinates.

### Full description template

Literal text plus fields `{code}`, `{number}`, `{name}`, `{elevation}`, `{param.<name>}` and
`{param.<name>:<format>}`. Formats follow label property formatting (precision, unit, rounding, sign),
so a template and a label style describe a value the same way. Braces that are not a known field are
a validation error.

### Validation and determinism

- A set is refused at save when two rules share the same pattern (`key_pattern_duplicate`), when a
  parameter name repeats, when a field is unknown, when a layer name is invalid, or when the rule
  count exceeds 500 or the set count exceeds 8.
- A wildcard rule that can never match, because an earlier rule with the same pattern is not
  `continue_fill`, is reported as shadowed by the set validation report; the set still saves because
  the order is deterministic.
- The same rule set and the same raw description always produce the same display record and full
  description, independent of the point order and of thread count.

### Reapply report

`point description-keys reapply` takes a selection, or the whole document, and returns per point the
old and new display record and full description, counts of changed and unchanged points, of rules that
failed to evaluate, and of truncated descriptions. It writes nothing to authored fields, which is what
makes it usable on locked points and after a rule set change.

## 6. Point groups

A point group is a named rule set whose member set is derived. It never stores its members; it
re-evaluates from the rules and the current points (CB-SURV-007).

### Group record

```text
PointGroup
  name            Text        unique in the document, <= 128 bytes
  include         [Rule]      empty means every point
  exclude         [Rule]
  priority        u32         unique in the document; resolves overrides
  draw_order      i32         paint order in views
  overrides       Option<StyleId> point_style
                  Option<StyleId> label_style
```

### Rule grammar

Each rule is an expression over one point, or one of the list and reference atoms.

```text
expr   := or
or     := and { "OR" and }
and    := unary { "AND" unary }
unary  := [ "NOT" ] atom
atom   := "(" expr ")" | test | range | membership | boundary | numbers
test   := field op value
range  := number "in" number ".." number
field  := number | name | elevation | raw_description | full_description | property.<name>
op     := "=" | "!=" | "<" | "<=" | ">" | ">=" | "matches"
value  := number | string
membership := "group" "(" name ")"
boundary   := "within" "(" object ")" | "outside" "(" object ")"
numbers    := "numbers" "(" number | number ".." number [ "," ... ] ")"
```

| Atom | Matches |
|---|---|
| `number` comparisons | The point number, compared as an integer |
| `name` comparisons | The point name; `=` and `!=` compare text case-insensitively, `matches` takes a glob |
| `elevation` comparisons | The elevation; a point without elevation never matches, and `NOT` applies to that false result |
| `raw_description` or `full_description` `matches` | Anchored glob with `*` and `?` |
| `number in a..b` | Inclusive range |
| `property.<name>` | A typed value of the named property; length and angle compare in meters and radians; enumeration compares its choice text |
| `group(name)` | Membership in another group |
| `within(object)` / `outside(object)` | Planar containment in a closed polygon or closed object, with the planar tolerance of `arc-base`; a point exactly on the boundary counts as inside |
| `numbers(...)` | An explicit list of numbers and ranges |

Semantics:

- Membership is plain two-valued logic. A comparison whose field is absent is false; `NOT` of a false
  clause is true. This is stated in the group report so a user can see why a point without elevation
  entered a negated rule.
- A point is a member when it matches at least one include rule, or the include list is empty, and
  matches no exclude rule. Exclude always wins.
- Rules are parsed into records when the group is saved; the string form exists for editing,
  scripting and review. Parse errors are refused at save with the position in the expression.
- Bounds: at most 64 clauses per rule, nesting depth 8, identifier length 64, at most 200 rules per
  group. Exceeding a bound is refused at save.
- A nested group reference is resolved by name or identifier. Nesting depth is limited to eight
  groups; a cycle, including self-reference, is refused at commit with the cycle path named
  (`group_cycle`, `group_depth_exceeded`).
- A rule that cannot be evaluated, for example because a named property definition no longer exists,
  marks the group failed and names the rule. Membership stays at its last successful result and is
  shown stale; other groups are unaffected.

### Override resolution

The display record of a point is assembled slot by slot, in this order:

1. Document defaults for point style, label style, layer and symbol scale.
2. The description key assignment of section 5.
3. Group overrides: the group with the highest `priority` among the member groups that define the
   slot supplies it. Groups define only point style and label style; layer, symbol scale and rotation
   come from keys or defaults.

Equal priorities are refused at commit so the resolution is deterministic. Overrides are display
values: applying, changing or removing a group never writes a point, never changes a revision and
never triggers regeneration (CB-SURV-008, PT-039). The display record records for each slot which rule
set and rule, or which group, supplied it, so the interface can answer where a style came from.

### Re-evaluation

Membership is invalidated by the changes below and recomputed as a derived node (CB-SURV-007). The
transaction reports the affected point set, so membership updates incrementally rather than rescanning
the document.

| Change | Re-evaluates |
|---|---|
| Point created, deleted, renumbered | That point in every group |
| Coordinates, elevation, descriptions or properties changed | That point in every group; boundary and spatial rules re-evaluate only for points in the changed region |
| Description key set changed or reapplied | Points whose full description changed |
| Group rules, priority or overrides changed | That group only |
| Boundary object edited | That group, for points inside the union of the old and new boundary |
| Nested group re-evaluated | The groups that reference it, deepest first |
| Surface edit moving linked elevations | The affected points, then the rules that read elevation |

Ordering of members and of reports is by number, then identifier, so iteration is deterministic.
Cost target: a full re-evaluation of one group over one million points within 500 ms on the reference
workstation, and an incremental update of 1 000 affected points within 50 ms.

## 7. Copy, import and export

### Copy inside a document

A copy creates new identifiers, never aliases. The number comes from the allocation strategy with the
chosen collision policy, `renumber` being the default so a copy completes without a prompt. Locks are
not copied unless `copy_locks` is set. Properties copy with their definitions. The elevation link is
not copied unless `copy_links` is set, and a copied link points at the same surface. Group membership
is never copied: the copies are grouped by the rules of the target document like any other point.

### Copy between documents

`point copy` (CB-SURV-014) reads points from a second document, open in the same session, and writes
them into the current one in one transaction.

- Numbers resolve by the same collision policies, `skip` by default.
- Every copy records `source` with the source document identifier, source point identifier, source
  number and the checksum of the source document revision. The record is visible in the table, in the
  inspection panel and in reports, and it is what makes a later synchronization possible.
- Properties are matched by name. A value whose definition is absent in the target is dropped and
  reported as `property_unknown`. A value whose definition has a different type is converted when the
  conversion is lossless and dropped with a report otherwise.
- Elevation links are never copied between documents, because a surface of the source document is not
  the target's surface. Re-establishing a link is an explicit command.
- Groups, styles and layer assignments: styles are matched by identifier when the two documents share
  a library, otherwise by name; an unmatched style reference falls back to the document default and is
  reported. The copy report lists points written, skipped, refused and the property, style and layer
  approximations.

### Import

A delimited text import is driven by a format definition:

```text
PointFormat
  encoding        utf-8 (a leading byte order mark is accepted)
  separator       one character, default comma
  header_lines    u32
  columns         [ColumnSpec]      order in the file, at most 128
  skipped_columns [u32]
  units           linear unit of the source, default the document unit
  crs             source CRS, default the document CRS
  decimal         . or ,
  thousands       none | space | comma | period
  duplicate       fail | skip | renumber | merge | overwrite
  start_number    Option<u32>

ColumnSpec
  field           number | name | easting | northing | elevation | description | property.<name>
  value_type      as in ParameterSpec
```

Reading and mapping rules:

- Rows are decoded streaming, at most one staging chunk ahead. A row is validated before it reaches
  the staging table: field parsing, coordinate finiteness, description length, property types and
  number domain. A rejected row produces one entry with its line number, the field, its code and at
  most 128 characters of the offending text, and the import continues (CB-SURV-003).
- Coordinates convert from the source unit and CRS through the document coordinate reference. The
  import states the transformation it used and its maximum displacement; a source extent outside the
  area of use of the document CRS is reported as an import warning (CB-GEO-012).
- Column order, headers, skipped columns, decimal and thousands characters are applied before
  validation, so an error names the field rather than the raw column index.
- The original file is stored in the document package with its checksum, as every import must. A
  second import of a file with the same checksum and the same format definition reuses the stored copy
  instead of storing it again.
- The import writes a loss and error report: counts of created, merged, overwritten, skipped,
  renumbered and refused rows, plus every rejected row and every property or column the definition
  could not map.
- Row counts: created + merged + overwritten + skipped + renumbered + refused + rejected equals the
  number of rows read. A test asserts this identity (PT-057).

### Export

`point export` writes the same format definition outward (CB-SURV-004):

- The selection is a point group, an explicit selection, a number range or the whole document.
- Coordinates export in the document CRS or in a named export CRS, as grid or as ground coordinates,
  and every file states which of the two it contains. Ground export applies the combined scale factor
  of the document at each point.
- Columns are the format definition's columns plus the optional identifier and source columns. When
  the format can carry the object identifier, an export writes it, so a re-import updates the same
  point instead of duplicating it; when it cannot, the export report lists the identifiers as dropped.
- Values the format cannot carry, for example properties without a column, are listed in the export
  report rather than silently omitted.
- Export of one million points streams; it never materializes the whole set in memory (PT-026).

## 8. One million points

### Scenario

A delimited file of 1 000 000 rows and six columns - number, easting, northing, elevation, code and name
- about 120 MB, in the document CRS and the meter, imported with an explicit duplicate policy. This is
the scale of the epic's first acceptance criterion and of the point definition data a surface later
consumes (CB-SURF-007).

### Pipeline

```mermaid
flowchart LR
    F[Source file] --> R[Streaming reader]
    R --> D[Row decoder and validator]
    D --> E[Row error report]
    D --> T[Unit and CRS conversion]
    T --> S[Staging table]
    S --> C[Publish transaction]
    C --> N[Number and planar indexes]
    C --> G[Point group evaluation]
```

| Stage | Bound |
|---|---|
| Reading | One staging chunk ahead, 65 536 rows; never the whole file |
| Validation | Per row, streaming, constant work per field |
| Conversion | Per row, through the document reference |
| Staging | Appended in chunks to an import-private table inside the package, journaled, invisible to readers |
| Publish | One transaction that moves the staged rows into the point table, updates both indexes and commits the journal entry |
| Groups | One evaluation pass over the affected point set, not per point |

Staging exists so the import stays atomic without holding a million records in memory: the document
only changes at the publish transaction, so undo removes the whole import and a cancelled or crashed
import leaves the point table at its previous revision. A staging table left behind by a crash is
discarded when the document is opened and is reported once.

### Targets

The targets below are acceptance targets measured on the reference workstation of the architecture
overview, with a generated fixture, in the benchmark job rather than in the unit test suite.

| Metric | Target |
|---|---|
| Import of the 1 000 000 row file | 90 s or less, cancellable, progress at least every 50 000 rows |
| Peak resident memory above the document baseline | 400 MB or less |
| Package growth for the points | 200 MB or less uncompressed |
| Group evaluation after publish | 500 ms or less per group |
| First table page after import | 200 ms or less |
| Export of the same points | 60 s or less |
| Interactivity during import | The viewport and the rest of the document stay usable; no modal wait |
| Determinism | Same file, definition and policy produce the same numbers, coordinates and descriptions, in the same order |

A 50 000 row slice of the same fixture runs in continuous integration as an ordinary integration
test, so a regression in the pipeline is caught without a long benchmark (PT-057).

### Reports

The import result carries the row accounting, the error table and the policy counters. The headless
CLI writes the error table to a path when one is given and always reports the summary; an import with
rejected rows exits non-zero only with `--strict`, and the report carries the rejections either way.

## 9. Acceptance tests

Legend: **U** a unit test of the model crate, **I** an integration test through a command on a
document, **C** a headless run through the command line interface or the automation protocol, **B** a
benchmark job. Every test names its expected observation; a test that cannot state its tolerance uses
the planar and elevation tolerance of `arc-base`.

Fixtures are generated by test fixtures in this repository. No third-party sample files are used, and
reference values are hand-computed or derived from a published formula.

### Record, numbers and lock

| ID | Level | Scenario | Expected result |
|---|---|---|---|
| PT-001 | I | Create a point with every field, save, reopen; create one with no elevation and no name | Fields read back identical; absent elevation stays absent and is not zero; the description is trimmed once |
| PT-002 | I | Create a second point with an existing number | Refused with `number_in_use`, the first point unchanged, the report names the number |
| PT-003 | U | Allocate with numbers 0, -1, 4_294_967_295 and 4_294_967_296 | 0, -1 and 4_294_967_296 refused as out of domain; 4_294_967_295 accepted once; the next allocation fails with `numbering_exhausted` |
| PT-004 | B | 100 000 points: identifier lookup, number lookup, radius query, package size | Each query under 1 ms; the package stays within the cost budget of section 2 |
| PT-005 | I | Renumber pending import rows with `renumber` while the highest number is 4_294_967_295 | The command fails with `numbering_exhausted` and writes nothing |
| PT-006 | U | Attempt to write a non-finite northing | Refused with `coordinate_not_finite`; the point keeps its previous value |
| PT-007 | I | Delete a point, save, reopen, undo the deletion | The number is free after the deletion; undo restores the point, its number and its fields |
| PT-008 | I | Edit, delete, renumber and relink a locked point; then unlock and edit | Every write is refused with `point_locked` and listed per point; after unlock the same edits succeed |
| PT-009 | I | Bulk edit 10 points of which 3 are locked, with `on_locked = report` and with `abort` | With `report`: 7 changed, 3 refusals named, transaction committed. With `abort`: nothing changed, 3 refusals listed |
| PT-010 | I | Apply and reapply description keys on a locked point | Display record and full description update, no refusal, no authored field changed |

### Creation

| ID | Level | Scenario | Expected result |
|---|---|---|---|
| PT-011 | I | Create at a picked location with the default allocator | Point created at the pick within the planar tolerance with the highest number plus one |
| PT-012 | I | Create at station and offset of an alignment, with an elevation from a profile | Coordinates equal the station-offset solution within tolerance; the elevation equals the profile elevation |
| PT-013 | I | Create by bearing-bearing and by distance-distance intersection | Solutions equal hand-computed values; parallel or non-intersecting inputs are refused with no point created |
| PT-014 | I | Create by bearing-distance, including the two-solution case and the no-solution case | The chosen solution matches hand computation; the no-solution case is reported and creates nothing |
| PT-015 | I | Create along an object by interval and by division, and at object vertices | Interval and division point counts match the specification of the command; vertices produce one point per vertex without duplicates at shared ends |
| PT-016 | I | Create at a surface elevation and by slope, grade and distance from a point | Elevations equal the surface query within tolerance; slope and grade solutions equal hand computation |
| PT-017 | I | Create a run with a start value and each collision policy against an existing point | The start value seeds numbering; `skip` creates nothing, `renumber` creates with a new number, `fail` refuses the run and writes nothing |

### Import and export

| ID | Level | Scenario | Expected result |
|---|---|---|---|
| PT-018 | I | Import with column order, separator, skipped columns, header lines, decimal comma, source unit and source CRS | Every mapped value lands in the named field after unit and CRS conversion, within tolerance; skipped columns are ignored |
| PT-019 | I | Import a file with malformed numbers, a short line, an over-long description and a bad property value | One entry per rejected row with its line number and code; all valid rows are imported; the process succeeds |
| PT-020 | I | Import one file with each duplicate policy against existing and same-file duplicates | Counters and outcomes match the policy table exactly, including same-file resolution in file order |
| PT-021 | I | Import a row whose number is locked, under `merge` and under `overwrite` | Row refused with `point_locked`, counted as refused, the locked point unchanged |
| PT-022 | I | Import a file twice, and import a file with the same checksum and the same definition | The original is stored once; the second import reports the stored copy; no duplicate storage entry |
| PT-023 | I | Export by group, by selection and by number range; export in another CRS; export as grid and as ground | Row sets match the filters; coordinates match the reference transformation; the file or report states grid or ground; ground distances match the combined factor |
| PT-024 | C | Export with identifier and source columns, then re-import | The same points are updated, no duplicates, the report lists no dropped identifiers |
| PT-025 | I | Export with properties but a definition without property columns | The report lists the dropped properties; the rows are otherwise correct |
| PT-026 | B | Export one million points | Within the target of section 8 and with bounded memory |

### Tabular editing and transformations

| ID | Level | Scenario | Expected result |
|---|---|---|---|
| PT-027 | I | Sort by number, name and elevation, filter by group and by expression, then change the selection in the viewport | Table order and row set match the sort and filter; table selection and viewport selection are the same set |
| PT-028 | I | Multi-row edit of elevation and a property across a filtered set | Every visible row is edited in one transaction; undo reverts the whole set at once |
| PT-029 | I | Multi-row edit containing locked points, in both `report` and `abort` modes | Per-point refusals named; `report` applies the rest, `abort` changes nothing |
| PT-030 | I | Translate, rotate and scale a selection about a base point; shift elevations by a delta | Coordinates equal the transformed hand-computed values within tolerance; elevations shift by exactly the delta; one journal entry per command |
| PT-031 | I | Renumber by offset and by sequence, with and without collisions | Offset and sequence results match the command specification; a collision under `fail` refuses the command and writes nothing; `renumber` is never applied to an existing point |

### Point groups

| ID | Level | Scenario | Expected result |
|---|---|---|---|
| PT-032 | U | One rule per atom kind: number comparison and range, name glob, description glob, elevation range, property comparison, explicit list | Each rule matches exactly the expected point set; the parsed record equals the written expression |
| PT-033 | I | Change a point number, coordinates, elevation, description and property; create and delete points | Every group containing the point updates after the transaction without a manual rebuild; group counts match |
| PT-034 | I | A group with an include rule that a point matches and an exclude rule that it also matches | The point is not a member; removing the exclude makes it a member |
| PT-035 | I | Reference group B from group A, then create a cycle A to B to A, and a chain deeper than eight | A follows B's members; the cycle is refused at commit with the path named; the deep chain is refused with `group_depth_exceeded` |
| PT-036 | I | Boundary rule inside and outside, with a point exactly on the boundary and a point in a hole | Inside includes the boundary point; outside excludes it; the hole is respected |
| PT-037 | I | Property rule on a point without the property; rule naming a deleted property definition | The point is not a member; the report counts the absent value; the deleted reference marks the group failed, names the rule and keeps the last members stale |
| PT-038 | I | Two groups whose priority is equal, and two groups that both override point style | Commit refused on equal priority; with distinct priorities the higher one supplies the slot and the display record names the source |
| PT-039 | I | Apply a group override and change it, then inspect the point revision and the regeneration graph | No point revision changes and no design node recomputes; the display record changes only |
| PT-040 | I | A locked point that is a member of a group with an override | The point is drawn with the override; no write, no refusal |

### Description keys

| ID | Level | Scenario | Expected result |
|---|---|---|---|
| PT-041 | I | Create a point with a raw description matching a rule with a style, label style, layer, symbol scale, rotation parameter and full description template | The display record holds every assigned slot; the rotation equals the parameter in the document convention; the full description equals the formatted template |
| PT-042 | U | A required integer parameter receives text; a rule with an optional absent parameter with a default | The first rule does not match and the next rule in the set is tried; the absent optional parameter takes its default |
| PT-043 | I | Two sets that could both match, and a rule with `continue_fill` followed by a rule that fills an empty slot | The first set wins; the second rule fills only the unclaimed slot; at most four rules contribute |
| PT-044 | I | Change a rule set and reapply over a selection containing locked points | The report lists old and new values per point, the changed count, and no authored field changes; locked points reapply without refusal |
| PT-045 | I | Save two rules with the same pattern, and a wildcard rule shadowed by an earlier exact rule | The duplicate is refused with both rule indices; the shadowed rule is listed by validation and the set still saves |
| PT-046 | I | Full description template with an unknown field, and a template whose output exceeds 1024 bytes | The unknown field is refused at save; the long output is truncated and counted in the report |

### Properties, surface links, geodetic and reports

| ID | Level | Scenario | Expected result |
|---|---|---|---|
| PT-047 | I | Assign each property type a valid and an invalid value, in the table and through import | Valid values store typed; invalid values are refused per point with `property_type_mismatch` or `property_unknown` |
| PT-048 | I | Use a property in a table column, a label and an export | Value, formatting and units match the definition in all three |
| PT-049 | I | Link points to a surface, then raise the surface by 0.5 m and rebuild | Every unlocked linked point moves by the interpolated change within tolerance; the report lists each changed point |
| PT-050 | I | Lock one linked point, then edit the surface | The surface commits; the locked point keeps its elevation; the link is `blocked` and the refusal names the point; the report counts it |
| PT-051 | I | Assign elevations once, then edit the surface | The once-mode points do not change; the link mode is cleared after the assignment |
| PT-052 | I | Show and accept latitude, longitude and ellipsoidal height for a point | Values match the reference inverse transformation within tolerance; an invalid latitude or longitude is refused and no coordinate is written |
| PT-053 | C | Point list report from a template, inverse between two points, station and offset to an alignment | Report columns and values match the template; the inverse matches hand computation; station and offset match the alignment solution |

### Copies between documents

| ID | Level | Scenario | Expected result |
|---|---|---|---|
| PT-054 | I | Copy points into a document with existing numbers under each collision policy | Points, numbers and `source` records match the policy; the source document keeps its points unchanged |
| PT-055 | I | Copy points whose property definitions differ in name and in type | Same name and type copy; same name different type convert when lossless and drop with a report otherwise; missing definitions drop with `property_unknown` |
| PT-056 | I | Copy inside one document with and without `copy_locks` and `copy_links` | New identifiers, numbers by policy, locks and links only when requested, group membership recomputed from the rules |

### Large import

| ID | Level | Scenario | Expected result |
|---|---|---|---|
| PT-057 | C | Import the 50 000 row fixture with a chosen duplicate policy and a set of injected bad rows | Row accounting identity holds; every rejected row is reported once; group counts match; the run exits zero, or non-zero with `--strict` |
| PT-058 | C | Cancel the import halfway, and simulate a crash after a staging chunk | The point table keeps its previous revision, no index refers to staged rows, and reopening discards the staging table with one report |
| PT-059 | B | Import, export and re-import the one million row fixture | Within the targets of section 8; the re-import produces the same numbers, coordinates and descriptions, in the same order |

### Capability coverage

- CB-SURV-001: PT-001 to PT-007.
- CB-SURV-002: PT-011 to PT-017.
- CB-SURV-003: PT-018 to PT-022, PT-057, PT-058.
- CB-SURV-004: PT-023 to PT-026, PT-059.
- CB-SURV-005: PT-027 to PT-029.
- CB-SURV-006: PT-030, PT-031.
- CB-SURV-007: PT-032 to PT-037.
- CB-SURV-008: PT-038 to PT-040.
- CB-SURV-009: PT-041 to PT-046.
- CB-SURV-010: PT-032, PT-047, PT-048.
- CB-SURV-011: PT-049 to PT-051.
- CB-SURV-012: PT-052.
- CB-SURV-013: PT-053.
- CB-SURV-014: PT-054 to PT-056.

### Issue acceptance criteria

| Criterion | Tests |
|---|---|
| One million points import with per-row error reporting and a chosen duplicate policy | PT-019, PT-020, PT-057, PT-059 |
| Point group membership re-evaluates automatically when points change | PT-033, PT-034, PT-037 |
| Description keys assign style, label style, layer and rotation on import and on reapply | PT-041, PT-044 |
| Locked points refuse edits and the refusal is reported | PT-008, PT-009, PT-021, PT-050 |
| Points linked to a surface follow surface edits | PT-049, PT-050, PT-051 |

## 10. Outside this document

- Raw observation files, reduction, networks and adjustment: CB-SURV-020 to CB-SURV-026 and
  CB-SURV-033 to CB-SURV-038, with [OQ-01 and OQ-02](../product/open-questions.md).
- Coordinate reference definitions, transformations and area-of-use checks: CB-GEO-001 to CB-GEO-012
  in [geospatial](../product/capabilities/01-geospatial.md).
- Surface definition data built from points, and triangulation: CB-SURF-001 to CB-SURF-022 in
  [surfaces](../product/capabilities/03-surfaces.md).
- Style resources, label styles and their presentation: [styles and labels](styles-and-labels.md).
- Format mapping rules, loss reports and identifier exchange for LandXML, IFC and GIS:
  [interoperability](interoperability.md) and CB-IO-001 to CB-IO-015.
