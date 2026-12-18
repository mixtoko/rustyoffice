# Gaps: password-protected (encrypted) files (2026-12-18)

## Inventory before this wave

- `binario::tipo` recognised an encrypted OOXML file (a compound file with `EncryptedPackage`)
  and the legacy binaries with RC4, and the app refused them with "the file has a password".
- Encrypted OpenDocument files were not recognised at all: the translator got encrypted XML.
- No password dialog, no way to save with a password, nothing kept the encryption on save.

## Prioritized list (what LibreOffice users meet most, first)

| # | Gap | Status |
|---|---|---|
| 1 | Open OOXML encrypted by Office 2010 and later (Agile: AES-128/256, SHA-1 to SHA-512, password key encryptor, data integrity HMAC) | Done (`crates/encryption/src/office.rs`) |
| 2 | Open OOXML encrypted by Office 2007 and by LibreOffice (Standard: AES-ECB, SHA-1, 50,000 rounds) | Done |
| 3 | Open ODF encrypted by LibreOffice 24.2+ (the whole package in `encrypted-package`, AES-256-GCM, Argon2id) | Done (`crates/encryption/src/odf.rs`) |
| 4 | Open ODF encrypted per entry (ODF 1.2/1.3: AES-256-CBC, PBKDF2-HMAC-SHA1 over a SHA-256 start key, SHA-256 1K checksum) | Done |
| 5 | Password prompt with a masked field, wrong-password message and retry, cancel (a button stays to type it later) | Done (`crates/app/src/interfaz/password.rs`) |
| 6 | Saving keeps the file encrypted with the same password and scheme family (Agile AES-256/SHA-512; ODF per entry or whole package, as it was) | Done (`crates/app/src/encrypted.rs`) |
| 7 | File > Save with Password... (Save As, then password and confirmation, as LibreOffice) | Done |
| 8 | File > Remove Password (saves the file again in the clear) | Done |
| 9 | Old OpenOffice 1.x/2.x ODF/SXW encryption (Blowfish-CFB, SHA-1 start key, PBKDF2 1024) | Done, tested with synthetic files only (no real sample at hand) |
| 10 | No plain-text leaks: the protection lives in the tab and is cleared only by Remove Password, so a protected document is never saved in the clear (a format without encryption is an error); no recovery copies; "View with LibreOffice" refused; a copy as text, web page, CSV, PDF or image is asked about first; PDFs made for the viewer are deleted with the tab or on exit; passwords only in memory, in zeroized buffers | Done |
| 10b | Hostile files: no clear entries next to encrypted ones in ODF, bounded PBKDF2/Argon2 work (one Argon2 key per file, at most 10 passes and 256 MiB), plain sizes reserved before inflating, no "stored entry" shortcut without a checksum | Done |
| 11 | Legacy binaries with a password to open: `.doc`, `.xls`, `.ppt` (RC4, RC4 CryptoAPI, XOR obfuscation in `.xls`) | Missing: needs per-record decryption inside the `binario` readers (FILEPASS in BIFF8, the table stream of Word, CryptSession10Container in PowerPoint) |
| 12 | "Password to modify" (ODF `loext:modify-passwd`/`modify-passwd`, OOXML `w:writeProtection`, `fileSharing`) | Missing: RustyOffice opens such files read-write without asking |
| 13 | Encrypted recovery copies and autosave (LibreOffice encrypts its autorecovery copy with the document's key) | Missing: protected documents get no recovery copy and are not autosaved |
| 13b | Agile files without a `dataIntegrity` HMAC, and Standard encryption (which has none) | Agile without it opens with a warning; Standard opens silently, as in LibreOffice and Office |
| 13c | Text the operating system or the allocator may keep: the dialog field reserves room so typing does not move it, but the clipboard, input methods and freed copies made by the text engine are outside RustyOffice's control | Partial |
| 13d | A protected document merged by mail merge or exported from the print dialog to a chosen file | Not asked about: these produce new documents at a path the user chose |
| 14 | Caching the decrypted package per tab | Missing: the first edit of an encrypted spreadsheet or document decrypts the file again (the same cost as opening it) |
| 15 | OpenPGP-encrypted ODF (LibreOffice "Encrypt with GPG key"), Office extensible encryption and certificate key encryptors | Not planned (rare); reported as "uses an encryption RustyOffice does not know (...)" |
| 16 | Interoperability with Microsoft Office itself | Unverified here: what RustyOffice writes opens in LibreOffice 26.8 and decrypts with msoffcrypto-tool (an independent implementation of Office's format); the `\x06DataSpaces` storage Office expects is written |

## How it is checked

- `cargo test -p encryption`: round trips, wrong passwords, tampering (HMAC), broken inputs,
  bounded work factors, and fixtures written by LibreOffice 26.8 (Standard OOXML, per-entry and
  whole-package ODF) and by msoffcrypto-tool (Agile SHA-512).
- `cargo test -p encryption -- --ignored libreoffice`: LibreOffice (headless, throwaway profile,
  through `herramientas/lo_password.py` and Python UNO) opens what RustyOffice encrypts, both from
  fixtures and from RustyOffice's own ODF writer, and refuses a wrong password.
- `cargo test -p app password`: the dialog flow end to end (ask, wrong, retry, edit, save, Save
  with Password, Remove Password, whole-package scheme kept).

## Performance

- Plain OOXML: nothing new on the path (encryption is detected by the compound-file signature,
  which was already checked).
- Plain ODF: one extra look at `META-INF/manifest.xml` per read (a ZIP index and about a kilobyte
  inflated).
- Encrypted files: per-entry ODF derives each key in parallel threads; whole-package ODF pays
  Argon2id with LibreOffice's parameters (64 MiB, 3 passes) once per read; Agile pays 100,000
  SHA-512 rounds. Saving encrypts and then decrypts the result once to check it opens.
