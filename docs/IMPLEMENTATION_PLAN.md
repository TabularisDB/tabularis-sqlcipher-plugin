# SQLCipher release checks

The [agreed scope](https://github.com/TabularisDB/tabularis/issues/757#issuecomment-7581795495)
covers existing SQLCipher 4 databases using a passphrase and default settings.
Use a disposable copy with a known row for these checks.

## Before publishing

1. Confirm the [file-driver UI change](https://github.com/TabularisDB/tabularis/pull/2259)
   is in a released Tabularis build. Match `min_runtime_version` to that release.
2. Run the manual Release workflow. Download the ZIP for each platform and
   install it in a clean Tabularis profile. Verify the passphrase field appears
   for SQLCipher only.
3. Test an incorrect passphrase, a zero-byte file and a missing file. No
   test may create or modify any of these files. Test a valid passphrase
   containing a quote and confirm that the connection succeeds.
4. Save the connection. Confirm the passphrase is absent from the connections
   file and logs. Restart Tabularis, reconnect, replace and clear the stored
   passphrase. A missing keychain entry must prompt the user to set it again.
5. Inspect the schema, read the known row, verify paging and check that
   writes fail in read-only mode. On a writable copy, insert a row, update it
   and verify the saved value after a restart. Delete the new row and check
   the result on a fresh read-only connection.
6. Align Cargo, manifest and changelog versions. Run the version check
   with the intended tag, then push that tag on the tested commit.
7. Verify the GitHub release has five ZIPs and the standalone manifest.
   [Register the plugin](https://registry.tabularis.dev/submit) on first
   publication and test installation from the catalogue.
