# Geo reference

Every CivilBuilder document stands on one coordinate reference record, and every later object
inherits it. This document specifies that record and the behavior built on it: the catalog and
custom definitions, the boundary between the shared coordinate services of `arc-core` and this
repository's model, the CRS change command with its maximum-displacement report, ground and grid
factors and their display, vertical references, north references, the georeference check that
gates every import, the reference vector corpus that fixes conversion correctness, and the
acceptance tests for CB-GEO-001 to CB-GEO-012. The object types are listed in the
[domain model](domain-model.md), transactions and the journal are `arc-doc` machinery, and survey
points that carry document coordinates are specified in `docs/architecture/survey-points.md`.

Where a capability row in
[geospatial](../product/capabilities/01-geospatial.md) and this document appear to differ, the row
fixes the scope and this document fixes the detail.

## 1. Terms

| Term | Meaning here |
|---|---|
| Coordinate reference record | The `CoordinateReference` object of a document: horizontal CRS, vertical reference, transformation pipeline, local origin, scale settings, display units. |
| Horizontal CRS | The definition of the document's planar or geographic coordinate axes, stored as WKT2. |
| Vertical reference | The document's height reference: a vertical datum name and a height kind. |
| Transformation pipeline | The recorded coordinate operation used when a conversion involving the document CRS needs a datum step. |
| Catalog | The offline CRS database shipped with the application, built from the EPSG Geodetic Parameter Dataset. |
| Area of use | The geographic region inside which a CRS or operation is intended for use, as a polygon from the catalog or from the WKT2 `USAGE` node. |
| Local origin | An authored point near the project at which the project-average factors are evaluated and the default view is centered. |
| Grid distance | A distance between stored coordinates as authored, before any ground scaling. |
| Ground distance | A grid distance divided by the combined scale factor, matching measurement on the terrain. |
| Combined scale factor | The product of the grid scale factor and the elevation factor. |
| Displacement | For a vertex, the ground distance between the position its stored coordinate values denote in the source CRS and the position the same values denote in the target CRS. |
| Reprojection | A CRS change that transforms every stored coordinate. |
| Reassignment | A CRS change that keeps every stored coordinate value. |
| Acceptance vector | One frozen input, pipeline and expected output triple used to verify coordinate operations. |

## 2. Coordinate reference record

### Fields

One record per document, created with the document, changed only by commands inside transactions.

```text
CoordinateReference (one per document)
  horizontal_crs         HorizontalCrs
  vertical_reference     VerticalReference
  transformation_pipeline Option<TransformationPipeline>
  local_origin           LocalOrigin
  scale_settings         ScaleSettings
  display_units         DisplayUnits

HorizontalCrs
  wkt2        Text                WKT2 definition, stored verbatim, non-empty
  code        Option<EpsgCode>    catalog code when the definition was taken from the catalog;
                                 dropped when the definition is edited

VerticalReference
  datum       Text                vertical datum name or code, non-empty
  height_kind ellipsoidal | orthometric
  geoid       Option<GeoidModel>  required for orthometric conversion; name, version, file identity

TransformationPipeline
  definition  Text                operation definition stored verbatim: catalog operation or pipeline string
  code        Option<EpsgCode>     catalog operation code when catalog-sourced
  accuracy    Option<Length>       stated accuracy from the catalog, shown in reports
  epoch       Option<Epoch>        decimal year; required when the pipeline or either CRS is dynamic

LocalOrigin
  easting     f64                  finite, meters in the document CRS
  northing    f64                  finite, meters in the document CRS
  elevation   f64                  finite, meters, orthometric or ellipsoidal per the height kind

ScaleSettings
  override    Option<Factors>      None: factors computed from the CRS (section 6)
                                 Some: grid factor and elevation factor, both finite and > 0,
                                 applied document-wide

DisplayUnits
  linear            meter | international_foot | us_survey_foot
  angular           decimal_degrees | dms | gradians
  station_format    prefix text, separator text, decimal places 0..=6

Factors
  grid        f64    point scale factor of the projection
  elevation   f64    terrain-to-ellipsoid reduction at the evaluation point
```

The model types hold definition strings verbatim and validate them syntactically: non-empty
definitions, finite origins, positive factors, enumerations closed at compile time. Parsing a
WKT2, resolving a catalog code and running an operation are never model work; they happen through
`arc-io-geo` at command time (section 4). A model value that fails syntactic validation is never
constructed, and a command that would write one is refused with the field named.

### Round trip

A new document stores CRS, vertical reference, local origin and units, and reopens with identical
values. Every authored field is written and read without re-encoding: the WKT2 string, the pipeline
definition and the datum name round-trip byte for byte, and every f64 field round-trips
bit-identically. A save may reorder storage blocks but never rewrites an authored value. The
acceptance test GT-001 pins this for the record and GT-006 for the headless document round trip.

### Local origin and precision

Geometry is stored in meters in the document CRS as f64 full coordinates; the local origin does
not offset stored values. It has three uses: the project-average factors of section 6 are
evaluated at it, a new view is centered on it, and a new local grid (section 3) is prefilled from
it. Display and export always use full CRS coordinates, with enough decimals for sub-millimeter
resolution at any magnitude. Viewports render relative to the camera, which keeps sub-millimeter
precision for georeferenced data; that rendering rule belongs to `arc-core` and is not retested
here. Moving the local origin changes no stored coordinate and no derived design data; it changes
the project-average factors and the default view placement only.

### Display units

Linear units, angular formats and station formats are document settings. Changing a display unit
never modifies stored values; it is one journaled change to the record, and no geometry node
recomputes. The unit identities are fixed: the meter is the storage unit, the international foot
is 0.3048 m exactly, and the US survey foot is 1200/3937 m exactly; the three are distinct
identities and no conversion between them is ever applied implicitly. Display conversion applies
the rational constants in a fixed operation order, meters to feet by multiplication with the
numerator and division by the denominator, so results are reproducible; a round trip in f64
differs from the source by at most two units in the last place. How documents and data that
predate the retirement of the US survey foot are handled is drafted in
[OQ-18](../product/open-questions.md); the ruling belongs to the maintainer.

## 3. Catalog, project location and custom definitions

The catalog ships with the application and works without a network. It is built from the EPSG
Geodetic Parameter Dataset, which the application bundles through the PROJ database of
`arc-io-geo`; both carry their source and licence lines wherever they are exposed to the user.

- Search accepts a code, a name fragment or a point inside an area of use. Each entry shows its
  WKT2 definition and its area of use on a map. Deprecated entries stay searchable and are shown
  marked; they are never proposed by CB-GEO-010 and are accepted only by explicit code entry.
- Setting an approximate project location, by coordinates or a basemap pick, proposes the catalog
  CRSs whose area of use contains the location. The proposal list is exact for the bundled catalog
  snapshot: a CRS is proposed if and only if its area of use contains the point.
- A definition not in the catalog may be stored verbatim as a custom CRS. A custom CRS without a
  WKT2 `USAGE` area has no area of use; the georeference check of section 9 then applies only the
  distance rule.

A local engineering grid is a custom CRS defined by origin, rotation and scale, or fitted to
control: with two or more point pairs, a similarity transformation (two translations, one
rotation, one scale) is fitted by the closed-form centroid solution for two pairs and by ordinary
least squares for more. The fit reports the parameters and the residual of every pair; a fit
whose pairs are too close together to fix rotation, or otherwise degenerate, is refused with the
reason named. Both directions of the fitted transformation are computed by the same parameters,
so the local and global coordinates of a control pair agree to within the pair's residual.

## 4. Responsibility boundary: `arc-io-geo` and `civilbuilder-model`

`arc-io-geo` in `arc-core` owns coordinate mathematics and data; this repository's model owns
document state and invariants. The boundary is:

| Concern | Owner |
|---|---|
| WKT2 parsing and validation, catalog lookup and search | `arc-io-geo` |
| Coordinate operations: projection, datum transformation pipelines, grid-based shifts, geoid interpolation | `arc-io-geo` |
| Candidate pipelines ranked by stated accuracy and area of use | `arc-io-geo` (query); the document records the choice |
| Point scale factor, convergence angle, geodetic forward and inverse on the ellipsoid | `arc-io-geo` |
| Area-of-use polygons and point-in-polygon queries | `arc-io-geo` |
| Unit identities and exact constants | `arc-base` |
| Unit, angular and station display formatting | presentation pass of `civilbuilder-ui` |
| Record types, syntactic validation, verbatim storage, journal and undo of record changes | `civilbuilder-model` |
| Choosing and recording the document pipeline and units | `civilbuilder-model`, through commands |
| Command flows: CRS change with preview (section 5), conversion tools (section 8), the import gate (section 9) | `civilbuilder-commands` calling `arc-io-geo` |

Rules that keep the boundary clean:

- `civilbuilder-model` never parses a definition string, never links a coordinate library and
  never computes a projection. A definition the model accepts syntactically can still be
  semantically invalid; that is discovered at command time through `arc-io-geo` and refused with
  the parse error and the field named.
- Coordinate arithmetic is deterministic: the same inputs, pipeline and library version produce
  bit-identical outputs, independent of batching or thread count, because each coordinate is
  transformed independently. The library version is pinned by the workspace lock file; the vector
  corpus of section 10 is frozen against it.
- An operation that needs a grid or geoid file that is not installed is not silently replaced.
  The candidate list shows it as unavailable with the file named; this is why grid distribution is
  an open question ([OQ-17](../product/open-questions.md)).

## 5. Changing the document CRS

The command changes the horizontal CRS of a document that already contains geometry. It runs in
one of two modes, and a document without geometry changes the record directly, with no mode
choice and no report.

**Reassign** keeps every stored coordinate value and replaces the record. The report carries one
mismatch line stating that stored values were authored under the previous CRS.

**Reproject** transforms every stored coordinate through the chosen pipeline. The flow:

1. Validate the target definition through `arc-io-geo`; refuse on parse failure with the field
   named. A catalog code alone is not enough: the stored definition must parse.
2. If source and target datums differ, list candidate pipelines ranked by stated accuracy and
   area of use, marking candidates whose grid files are absent. The user choice is recorded in
   the document, so the same input always produces the same coordinates. Without a choice the
   command stops; nothing is written.
3. Compute the preview, before any write: for every geometry vertex, the displacement defined in
   section 1, evaluated as the ground distance between the position the stored values denote in
   the source CRS and the position the same values denote in the target CRS. The report states
   the maximum displacement over all vertices in meters, the vertex count, the identifier of a
   vertex that attains the maximum, and the stated accuracy of the chosen pipeline.
4. On confirmation, commit one transaction: every vertex is written with exactly the previewed
   value, the record is replaced, derived data is invalidated and rebuilt, and the journal writes
   one undoable change. Undo restores the previous coordinates and record.

The displacement depends only on the two CRS definitions, not on the pipeline; the pipeline
appears in the report as its stated accuracy. When the two definitions denote the same position
for every vertex, the report states zero displacement and reassignment is safe; when they do not,
the report quantifies the error that keeping the values would introduce. Reprojection keeps every
vertex at its ground position within the pipeline's stated accuracy.

The preview is computed over all vertices with bounded, order-independent work: one operation
per vertex plus one inverse projection pair per vertex, executed with the document's parallel
budget. The previewed values are the committed values; a commit that differs from its preview is
a defect and fails GT-015.

## 6. Ground and grid

Geometry is stored in grid coordinates. The three factors of a point are:

- Grid scale factor: the point scale factor of the document projection, from `arc-io-geo`.
- Elevation factor: the terrain-to-ellipsoid reduction at the point, computed from the
  ellipsoidal height and the reference ellipsoid by `arc-io-geo`; the ellipsoidal height is the
  orthometric height plus the geoid undulation of the selected model, or, when no geoid is
  installed, the project mean ellipsoidal height stated for the document, which defaults to the
  local origin elevation.
- Combined scale factor: the product of the two. Ground distance is grid distance divided by
  the combined factor.

Factors are computed at a point, or as a project average evaluated at the local origin. The
authored override of section 2 replaces both factors document-wide when present; an override
never changes stored geometry, only reported distances. The project average and the override are
reported in the document settings with the mode stated.

Ground display mode scales displayed and reported distances: in ground mode a planar distance
between two points is divided by the combined factor at the evaluation point, and in grid mode
it is reported as stored. Every reported distance, in views, tables, labels, reports and
dialogs, states whether it is grid or ground; no reported distance is ever unlabeled. Toggling
the display mode is one journaled setting; no geometry node recomputes and no stored value
changes. The elevation source of a factor is always known: computed factors name the CRS or
override, and the geoid model name when one was used.

## 7. Vertical reference

The vertical reference names the document's vertical datum and height kind. Ellipsoidal heights
convert to orthometric heights through the selected geoid model; orthometric heights convert to
ellipsoidal heights through the same model. A document whose height kind is orthometric and
whose geoid model is not installed refuses conversions that need it with `geoid_unavailable`
naming the model and file, rather than assuming an undulation. Every elevation source outside
the record, an import, a geospatial layer or a surface, records its own vertical datum; the
import flag for a mismatch is specified in section 9.

## 8. North references and conversion tools

The document's north reference is a display setting over three norths: grid north, true north and
magnetic north. The convergence angle at a point is the signed angle from grid north to true
north, positive when true north lies clockwise of grid north, computed by `arc-io-geo`; the
relations between the norths are the identities `true azimuth = grid azimuth + convergence` and
`magnetic azimuth = true azimuth - declination`, with declination positive east. Magnetic north
comes from a user-entered declination or from a declination model evaluated at a date the user
chooses; the model file follows the distribution policy drafted for [OQ-17](../product/open-questions.md).
Directions display as bearings or azimuths referenced to the chosen north, formatted by the
presentation pass; no stored angle changes with the setting.

The conversion tools convert coordinates between any two catalog CRSs through a recorded
pipeline, compute geodetic forward and inverse problems on the ellipsoid, and show the cursor
position in up to three CRSs at once, each value produced by the same conversion path as the
tools. Tool results are reproducible, name the pipeline used and fall inside the tolerances of
`arc-base` against the vector corpus of section 10.

## 9. Area of use and the georeference check

Every import declares or asks for its CRS; the format-level declaration rules are specified in
[interoperability](interoperability.md) and are not repeated here. This section fixes the
georeference check that every import passes after decoding and before commit, in one report:

1. The source CRS must resolve through `arc-io-geo`. An unresolvable declaration refuses the
   import with `source_crs_unresolved`; nothing is published.
2. The imported extent must lie inside the area of use of the document CRS. Any part outside
   raises `outside_area_of_use`, a warning that names the CRS and the area. A custom CRS without
   a `USAGE` area skips this rule.
3. When the document already contains data, the imported extent must not be far from it: when
   the distance between the two extents exceeds 10 km, the default threshold fixed here, the
   import raises `far_from_data` with the distance stated. The threshold is adjustable once per
   import in the confirmation dialog; the default never changes by format or silently.
4. When the import declares a vertical datum different from the document vertical reference,
   the import raises `vertical_datum_mismatch` naming both datums, and the source keeps its own
   datum recorded per source.

All raised flags are reported together, before commit, and the import waits for confirmation on
each; there is no case in which an import commits past an unconfirmed flag. The same
area-of-use rule guards the target CRS in the change command of section 5: a document extent
outside the target area of use is a warning in the preview, not a block. Geospatial layers are
gated the same way on attach.

## 10. Acceptance vector corpus

Conversion correctness is verified against a frozen vector corpus checked into this repository
under `assets/reference/geo-vectors/`, one line-oriented text file per family, generated once and
never silently regenerated: regeneration is a maintainer task that publishes a new corpus version
and a new pinned library version.

```text
vector      GT-V-###                 sequential, stable once frozen
source_crs  EPSG code or file reference to a WKT2 fixture
target_crs  EPSG code or file reference to a WKT2 fixture
operation   EPSG operation code, or pipeline string recorded verbatim
epoch       decimal year, present only when required
input       axis values in the axis order and units of the definition
expected    axis values, same convention
tolerance   absolute, in target axis units; defaults to the arc-base planar tolerance
source      one line stating where the expected values come from
licence     one line with the licence of that source
```

Expected values come from three sources, stated per vector: the pinned coordinate library
version recorded in the corpus header, cross-checked by an independent open implementation run
out of process; hand-computed values from published formulas for closed-form cases, similarity
fits, local grids and unit identities; and, for grid-based families, the recorded grid file.
Every vector carries its source and licence line. The corpus header carries the attribution of
the catalog data: the EPSG Geodetic Parameter Dataset, published by the International Association
of Oil & Gas Producers and used under its terms of use, as bundled with the PROJ database of
`arc-io-geo`, which is the pinned library of record.

The corpus covers every operation class in use, with at least two vectors per class:

- Projection between geographic and transverse Mercator, with points east and west of the
  central meridian (EPSG:4326 with EPSG:32633, and EPSG:25832).
- Web Mercator for tile services (EPSG:3857).
- A datum transformation through a catalog operation with a stated accuracy, and one through a
  Helmert-class operation.
- A grid-based shift and an ellipsoidal-to-orthometric conversion through a geoid model, each
  naming its grid file; these vectors exist once the file distribution is ruled on
  ([OQ-17](../product/open-questions.md)).
- A dynamic-frame case with an epoch.
- A local grid fitted by similarity, hand-computed.
- Unit identities and their round trips.
- Point factors: grid scale factor, elevation factor and combined factor at named points.
- Convergence angles east and west of the central meridian.

## 11. Acceptance tests

Legend: **U** a unit test of the model crate, **I** an integration test through a command on a
document, **C** a headless run through the command line interface or the automation protocol, **B**
a benchmark job. Every test names its expected observation; a test that cannot state its
tolerance uses the planar and elevation tolerance of `arc-base`. Fixtures are generated by test
fixtures in this repository; no third-party sample files are used, and reference values are
hand-computed, derived from a published formula, or taken from the frozen vector corpus.

### Record and units

| ID | Level | Scenario | Expected result |
|---|---|---|---|
| GT-001 | U | Author a full record, save the document and reopen it | Every authored field is bit-identical; the WKT2, pipeline and datum strings are byte-identical; derived data revalidates from the same revision |
| GT-002 | U | Construct a record with an empty WKT2, an empty datum name, a non-finite origin and a non-positive override factor | Each construction is refused with the field named; no record is created |
| GT-003 | I | Change the linear unit, the angular format and the station format of a document with geometry | The setting change is journaled; stored coordinates and geometry nodes are unchanged; every displayed value uses the new format |
| GT-004 | U | Convert meters to and from the international foot and the US survey foot with the defined operation order | Values are reproducible; a round trip differs from the source by at most two units in the last place; the two identities never mix in one conversion |
| GT-005 | I | Move the local origin of a populated document | No stored coordinate and no design node changes; the project-average factors and the default view placement follow the new origin |
| GT-006 | C | Create a document with a specified record headless, reopen it and read the record | All values are identical to the created record, including optional fields absent and present |

### Catalog, location and custom grids

| ID | Level | Scenario | Expected result |
|---|---|---|---|
| GT-007 | U | Search the bundled catalog by code, by name fragment and by a point in an area of use, offline | Each search returns exactly the expected entries; deprecated entries are marked; the WKT2 shown matches the catalog |
| GT-008 | C | Set a project location inside exactly two areas of use and one outside a third | The proposals contain the two containing CRSs and not the third; the proposal list is the same on repeat runs |
| GT-009 | U | Define a local grid by origin, rotation and scale; transform control points both ways | Local and global coordinates agree by the definition; the round trip is bit-identical for the same inputs |
| GT-010 | U | Fit a similarity transformation to two pairs, to four pairs, and to a degenerate set | Two pairs give the closed-form parameters with zero residuals; four pairs give the least-squares parameters with the expected residuals; the degenerate set is refused with the reason named |

### Changing the document CRS

| ID | Level | Scenario | Expected result |
|---|---|---|---|
| GT-011 | I | Reproject a document between two projected CRSs of one datum with known vertices | The report states the maximum displacement of section 1, matching the hand-computed or corpus value; every vertex commits to the previewed value; undo restores every coordinate |
| GT-012 | I | Change to a CRS on another datum with one candidate needing an absent grid file | The candidate list ranks by stated accuracy and area of use, marks the grid candidate unavailable with the file named, and records the chosen pipeline in the document after commit |
| GT-013 | I | Reassign the CRS of the same document | No coordinate changes; the record is replaced; the report carries the mismatch line |
| GT-014 | I | Change the CRS of an empty document | The record changes directly, with no mode choice and no report |
| GT-015 | I | Reproject, then compare the committed coordinates with the previewed values | The two agree bit for bit; the report names the vertex attaining the maximum; a disagreement fails the test |
| GT-016 | B | Reproject a one-million-vertex document headless | Preview and commit complete within the interaction targets of the [architecture overview](overview.md) |

### Ground and grid

| ID | Level | Scenario | Expected result |
|---|---|---|---|
| GT-017 | U | Compute the three factors at named points from the document CRS | Each factor matches the corresponding corpus vector within tolerance; the combined factor is the product |
| GT-018 | I | Toggle ground display mode and inspect a view, a table, a label and a report | Every reported distance is labeled grid or ground; ground values equal grid values divided by the combined factor at the evaluation point; no stored value changes |
| GT-019 | I | Author a factor override and inspect distances | The override applies document-wide and is stated in the settings; removing it restores computed factors |
| GT-020 | U | Compute the elevation factor with a geoid installed and without one | With a geoid, the undulation comes from the model; without one, the stated project mean height is used, defaulting to the local origin elevation; the source of each factor is reported |

### Vertical, north and conversions

| ID | Level | Scenario | Expected result |
|---|---|---|---|
| GT-021 | U | Convert ellipsoidal and orthometric heights through the selected geoid | Values match the corpus vectors within tolerance; without the model file the conversion is refused with `geoid_unavailable` naming the file |
| GT-022 | I | Set each north reference with a declination and a convergence at a known point | True, grid and magnetic azimuths follow the identities of section 8; bearings and azimuths display per the chosen north; no stored angle changes |
| GT-023 | I | Convert coordinates between two catalog CRSs through a recorded pipeline | Results match the corpus vectors within the recorded tolerance; the tool names the pipeline used |
| GT-024 | U | Solve geodetic forward and inverse problems on the ellipsoid | Results match the hand-computed published examples within the arc-base tolerance |
| GT-025 | I | Show the cursor position in three CRSs at once | Each value equals the conversion of the cursor coordinate through the recorded path of section 8 |

### Area of use and the import gate

| ID | Level | Scenario | Expected result |
|---|---|---|---|
| GT-026 | I | Import inside the area of use, and one whose extent crosses the boundary | The first raises no flag; the second raises `outside_area_of_use` naming the CRS and area, before commit, and publishes only after confirmation |
| GT-027 | I | Import 9.9 km and 10.1 km from existing data, then with a raised threshold | 9.9 km raises no flag; 10.1 km raises `far_from_data` with the distance stated; the raised threshold moves the flag accordingly |
| GT-028 | I | Import with a different vertical datum and with an unresolvable CRS | The first raises `vertical_datum_mismatch` and keeps the source datum recorded; the second is refused with `source_crs_unresolved` and publishes nothing |
| GT-029 | I | Import that raises two flags at once | Both flags appear in one report before commit; the import waits on each; committing confirms both |

### Vector corpus

| ID | Level | Scenario | Expected result |
|---|---|---|---|
| GT-030 | C | Run every corpus vector through the recorded operation with the pinned library | Every vector passes within its recorded tolerance; a failure names the vector identifier |
| GT-031 | U | Assert the coverage of the corpus against the class list of section 10 | Every class has at least two vectors; a missing class fails the check |
| GT-032 | U | Transform one coordinate set twice with different batch sizes and thread counts | The outputs are bit-identical; the operation is order-independent |

### Capability coverage

- CB-GEO-001: GT-001, GT-002, GT-006, GT-011 to GT-016.
- CB-GEO-002: GT-007.
- CB-GEO-003: GT-009, GT-010.
- CB-GEO-004: GT-012, GT-023, GT-030, GT-031, GT-032.
- CB-GEO-005: GT-021, GT-028.
- CB-GEO-006: GT-017 to GT-020.
- CB-GEO-007: GT-022.
- CB-GEO-008: GT-001, GT-005, GT-016.
- CB-GEO-009: GT-003, GT-004.
- CB-GEO-010: GT-008.
- CB-GEO-011: GT-023 to GT-025.
- CB-GEO-012: GT-026 to GT-029.

### Issue acceptance criteria

| Criterion | Tests |
|---|---|
| A new document stores CRS, vertical reference, local origin and units and reopens with identical values | GT-001, GT-002, GT-006 |
| Reprojecting a document with geometry reports maximum displacement before commit | GT-011, GT-013, GT-015 |
| Ground display mode reports distances labeled as grid or ground | GT-018, GT-019 |
| Imports outside the CRS area of use are flagged before commit | GT-026, GT-027, GT-029 |
| Coordinate conversions match reference values within tolerance | GT-023, GT-024, GT-030, GT-031 |

## 12. Outside this document

- Geospatial sources, live layers, rasters, web services, streaming and attribute mapping:
  CB-GEO-013 to CB-GEO-023 in [geospatial](../product/capabilities/01-geospatial.md); the
  georeference check of section 9 gates them on attach.
- The survey point record, numbering, locks and imports:
  `docs/architecture/survey-points.md`; geodetic point display (CB-SURV-012) uses the document
  pipeline and units fixed here.
- Which field of each exchange format declares its CRS, units and vertical datum, and the loss
  report of a declaration: [interoperability](interoperability.md).
- Grid and geoid file distribution and the US survey foot in legacy data:
  [OQ-17 and OQ-18](../product/open-questions.md); the drafts there are proposed with this
  specification, and the rulings belong to the maintainer.
- Document storage, transactions, the journal and camera-relative rendering: `arc-core`.
