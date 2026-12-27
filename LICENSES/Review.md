# Release checklist

## Repository boundaries

Keep the common first-party implementation together in LilyFrame. Use one codebase for all three options. The Unbound Web repository can follow its own release schedule while carrying identical terms. Keep customer agreements, private records, Nano sources and confidential services in separate private storage. A public exclusion notice does not hide a file or its Git history.

## For each public version

- Freeze the revision, tag the verified source and identify the first release carrying [these terms](../LICENSE). Check previous notices. Retain the rights attached to earlier releases. Do not publish private history inadvertently.
- Check every contribution and dependency for the rights needed on each route. Verify actual authority, earlier grants, corporate approvals and the [contributor agreement](../CLA.md). Do not assume that receiving open source code authorises proprietary distribution.
- Review [exclusions](EXCLUSIONS.md) before adding a new module. Keep standalone Nano binaries out of the public bundle unless specifically authorised.
- Check the source, docs and packaged notices for each runtime, native adapter, font, WebAssembly payload, installer and generated application. Make sure separately supplied binaries have matching notices and source where required. Do not relabel an old binary from another revision.
- Provide the exact corresponding source and build or installation information required for covered distributions. For network users of a modified AGPL version, check the prominent, free source offer under section 13. Verify the link against the deployed revision.
- Compare the French and English site, the published packages and unbound-web with this repository. Inspect the final archives, then validate the proprietary terms, revenue calculations and any support commitments with qualified counsel before relying on them.

The AGPL route has no commercial threshold. No Enterprise rights or response times arise without an agreement.

## Check package notices

From the LilyFrame root, run the first command to check the manifests and standalone notices.
The second also compares the licence and contributor agreement files with a local Unbound Web checkout.
Replace `../unbound-web` with its path.

```sh
python3 -I scripts/check-licenses.py
python3 -I scripts/check-licenses.py --unbound-web ../unbound-web
```

After an approved change to `LICENSE` or the terms in `LICENSES/`, regenerate the standalone notices,
review the diff and rerun the checks. The write command updates only generated notices in this repository.

```sh
python3 -I scripts/check-licenses.py --write
```
