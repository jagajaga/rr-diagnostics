# Find JLR factory package names

In **Configuration → Factory files**, enter an L322 VIN, a software number or both. Select **Choose SDD installer…** and open your authorized copy of the [SDD 169.00.001 full installer](https://diagnosticdelivery.jlrext.com/idscentral/SDD_169.00.001_FULL.exe). The Mac verifies the entire 3.5 GB file on each lookup without running it. The imported fault library alone cannot answer this search.

- **L322 VIN** accepts 17 characters beginning with SALLM or SALM. The lookup trims surrounding spaces, converts letters to uppercase and requires an exact match. This does not verify a check digit or physical vehicle.
- **Software number** accepts 3–64 ASCII characters with a digit and alphanumeric ends. Keep the original letter case, hyphens, underscores and periods. Omit the .zip extension. Verify which controller and identifier supplied the [reported number](module-parts.md).
- **Clear** removes the entries and results from this view. The reader keeps the VIN index in memory only for the lookup. The result contains no VIN. Keep the original installer, VIN and screenshots private. Sharing an existing diagnostic recording can separately disclose its VIN.

## How to read the result

**As-built archive** names the indexed batch containing a factory record for that VIN. The year in its filename can differ from the model year. The archive contents and present settings remain unknown. For a populated diagnostic summary use [SDD summary](configuration.md).

**Software archive** names an exact match in a JLR software catalogue spanning multiple vehicles. Current and Legacy refer to the two lists in this installer. The byte count is the listed archive size. It does not describe the size of an ECU memory area or which release is newest.

**These searches are independent.** Even if both return names, the installer tables used here establish no relationship between the software and the car. A missing result only means the requested entry was absent from the searched records. This feature cannot authorize a software update, detect a tune, restore a vehicle or establish firmware authenticity. It never fetches packages or sends vehicle commands.

For example, the [published L322 status report on page 2](https://www.fullfatrr.com/gallery/albums/userpics/15719/ECU%20status.pdf#page=2) lists calibration `BH42-12K532-NCK` for a **4.4 TDV8**. Both lists contain the corresponding archive, recorded at 148,155 bytes. This is a lookup example for a different engine. It supplies no basis to install that file on a 2008 3.6 TDV8.

## Source and verification

The [reader](../src/sdd/packages.rs) uses four XML files from `COMMON_JLR_SMPACK_SESSIONS/SOFTWARE_MANAGEMENT/SM_XML` in the pinned installer. Each table is verified separately after decompression. No original table is distributed with the app.

| Source | Check |
| --- | --- |
| L322_VIN_Index.xml | Match the full ID in 205,544 VIN records and read its package name. |
| L322_VIN_Packages.xml | Require one corresponding ZIP entry marked AsBuilt among 376 packages. |
| SOFTWARE_FILE_LIST.xml | Match the exact name including the appended .zip in 26,108 CalJLR records. The remaining DiffJLR item is excluded. |
| SOFTWARE_LEGACY_FILE_LIST.xml | Match against 33,030 CalJLR records. All current CalJLR entries also occur here. |

Duplicate matches and inconsistent size, type or recorded checksum between lists stop the lookup. A checksum comparison checks the metadata alone. Neither archive contents nor module software are read.

The optional Mac test uses a 2008 3.6 TDV8 VIN from the private index, the unrelated later calibration example, a legacy-only match and an absent VIN. It neither embeds nor prints the indexed VIN. To repeat with an authorized installer, run

```sh
SDD_FILE=/path/to/SDD_169.00.001_FULL.exe \
  cargo test --locked --lib sdd::packages:: -- --include-ignored
```
