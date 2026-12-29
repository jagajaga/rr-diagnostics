# Keep the original records

**Archives** protects the original log and SDD summary you select. Extracting a copy restores files to disk. It leaves the vehicle, current session, selected profile and AI permissions alone. There is no ECU recovery or whole-car rollback in RR Diagnostics.

## Save a version

1. Open a recording in **Session** or a trusted XML file in **Configuration → SDD summary**. Keep the originals. An unsaved recording is eligible. If two summaries are open, only the first is offered. Open the later one as the primary summary to archive it separately.
2. Select **Archives** and check **Session log**, **SDD summary** or both. Each input must be at most 8 MiB. The stored log is the UTF-8 session text in memory, including any RR scan header. The app reads the XML again and checks its SHA-256 against the version you reviewed. If it changed, reopen it first.
3. Pairing requires one recognized L322 VIN in each input and an exact match of all 17 characters. This cannot authenticate either file. The sidebar selection never supplies a missing VIN. Save raw CAN, incomplete recordings or records without a reliable VIN separately. The app rejects unrecognized files and excludes built-in synthetic sessions. It cannot identify every synthetic file supplied from disk.
4. Choose a long, unique password. At least 12 characters must remain after trimming outer whitespace for the length check. The password itself preserves that whitespace. The limit is 1,024 UTF-8 bytes after NFC normalization. Store it separately. There is no reset.
5. Choose **Encrypt and save…** and select a private local folder. Each save creates a new randomly named `.rrarchive`. Saving verifies decryption and checks the written bytes. Keep an independent second copy and test it before relying on it. Supplied archives can contain sensitive data. Use a protected local disk and avoid shared or synced folders.

## Verify and recover files

Choose **Open archive…**, enter the password and choose **Unlock and verify**. Check the time, masked VIN if present, file sizes and SHA-256 values against independent records. The time comes from the Mac at archive creation. The archive cannot establish the date of the underlying session or prove the origin of a file.

**Extract originals…** creates a fresh directory with one or two unencrypted files. The app uses fixed names and checks the output bytes. It requests owner-only POSIX permissions and exclusive publication. A filesystem that lacks these features may reject the operation. Check inherited permissions and backup or sync settings separately.

| Extracted file | Where to open it |
| --- | --- |
| Summary.xml | **Configuration → SDD summary → Open summary…**. Use **Compare…** for a later independent export from the same VIN. |
| Responses.log | **Session → Open responses…** |
| CAN.log | **Session → Open raw CAN…** |

Closing the archive or leaving the page clears the open review. Neither the password nor the archive has an MCP action. Any existing permissions on the original records remain in effect. Extracted copies can be shared like any other file.

## Recovery without the app

The [independent extractor](../tools/extract_records.py) works offline on a POSIX computer with Python 3.10+ and the Python `cryptography` package. Use a trusted copy of the script. Supply the encrypted file and a private existing output directory. Enter the password at the terminal prompt.

```sh
python3 -I tools/extract_records.py ~/Private/example.rrarchive ~/Private
```

This checks authentication and file structure. It can recover original bytes even when a diagnostic parser changes. It never interprets XML, verifies vehicle identity or connects to an adapter.

## File format

The [Mac writer](../Mac/RecordArchive.swift) uses an eight-byte ASCII marker `RRARCH01` and a fresh 16-byte salt as the authenticated header. CommonCrypto derives a 32-byte key from the NFC UTF-8 password using PBKDF2-HMAC-SHA256 with [600,000 iterations](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html#pbkdf2). [CryptoKit AES-GCM](https://developer.apple.com/documentation/cryptokit/aes/gcm/seal(_:using:nonce:authenticating:)) supplies a random 12-byte nonce, ciphertext and 16-byte tag in that order. The outer limit is 17 MiB.

Inside the authenticated payload, the first byte is 0 for diagnostic responses or XML alone and 1 for raw traffic. The next eight bytes are unsigned Unix seconds and the next four are the XML byte count, both big-endian. The XML bytes precede the remaining log bytes. At least one member must be present. The format stores no paths or programming instructions. File size and filesystem metadata remain visible. The [interoperability fixture](../tests/archive_fixture.py) contains only synthetic data and a public test password.

## Before changing a 2008 TDV8

The [IIDTool manual for 2006–09 L322, pages 32 and 37](https://www.fullfatrr.com/gallery/albums/userpics/10672/IIDToolV2.18.05-RR06.pdf#page=37) describes separate recovery operations in that tool. Establish compatibility and access to a working recovery tool before changing a setting.

| Area | What to verify independently |
| --- | --- |
| Central configuration | Preserve a known-good car configuration file (CCF) for this VIN. The manual describes a possible engine controller copy. Check currency and consistency before considering it. [JLR describes backup copies as service resources](https://topix.landrover.jlrext.com/topix/service/procedure/117581/PDF/be19f1d2-4b30-4f0f-800f-aa87d13e9d28/en_GB?page=1&uid=be19f1d2-4b30-4f0f-800f-aa87d13e9d28#page=10). |
| Body and lights | Preserve the Body Processor and Light Control Module settings individually. [GAP describes limited central coverage](https://www.gap-diagnostic.com/faq-items/how-can-i-have-access-to-the-complete-ccf-list/). |
| Air suspension | Preserve actual saved calibrations and independent height measurements. The original values can already be wrong. |
| Firmware or tune | Establish the exact hardware, original software, authorized procedure and an independently demonstrated recovery path if normal communication fails. A CCF, identifier, verification number or package name cannot reconstruct a firmware image. |

Save the full diagnostic report and fault context before any change. An SDD summary is a comparison record. Even a matching VIN and a verified archive leave ECU restoration unproven. No modification should be approved on this evidence alone.
