# Signing

What each published build carries, how to check a download, and how a maintainer turns each
signature on. The public commitments are in [`CODE_SIGNING_POLICY.md`](../CODE_SIGNING_POLICY.md).

| What | Proves | Needs | Builds |
|---|---|---|---|
| Update manifest signature (Ed25519) | an in-app update comes from this project | `UPDATE_SIGNING_KEY` secret, `UPDATE_PUBLIC_KEY` variable ([DEVELOPMENT.md](DEVELOPMENT.md#signed-updates)) | all, required |
| Build provenance attestation (Sigstore) | a file was built by this repository's release workflow, at a given commit | nothing (GitHub's own) | all |
| Apple Developer ID + notarization | macOS opens the app without a warning | the secrets below | all, once they are set |
| Authenticode through SignPath Foundation | Windows SmartScreen and antivirus programs trust the programs | the secret and variable below | stable releases (tags), once they are set |

Linux has no system-wide signature for an archive or an AppImage: the attestation is its proof.
The Flatpak bundle is checked the same way; once on Flathub, Flathub signs it.

## Checking a download

With the [GitHub CLI](https://cli.github.com):

```
gh attestation verify Borne-linux-x86_64.tar.gz --repo Lightmaster00/borne
```

It prints the workflow and the commit the file came from, and fails for any file this
repository's release workflow did not build. Without it, compare the file's SHA-256 with the
release's `SHA256SUMS`.

On macOS, `spctl --assess --verbose /Applications/Borne.app` says `accepted` and
`source=Notarized Developer ID` for a notarized build. On Windows, the programs' Properties ›
Digital Signatures tab names SignPath Foundation for a signed release.

## macOS: Developer ID and notarization

Needs a paid Apple Developer Program membership (99 USD a year).

1. In the Apple Developer account, Certificates › **+** › **Developer ID Application**. Create the
   request with Keychain Access (Certificate Assistant › Request a Certificate From a Certificate
   Authority, saved to disk), upload it, download the certificate and open it: it joins your
   keychain with its private key.
2. In Keychain Access, export that certificate *with its key* as a `.p12`, with a password.
3. In App Store Connect › Users and Access › Integrations › App Store Connect API, create a key
   with the **Developer** role. Download the `.p8` (only once) and note its Key ID and the
   Issuer ID shown above the list.
4. Add the repository secrets, from the folder holding those files:

   ```
   base64 -i developer-id.p12 | gh secret set MACOS_CERTIFICATE --repo Lightmaster00/borne
   gh secret set MACOS_CERTIFICATE_PASSWORD --repo Lightmaster00/borne
   base64 -i AuthKey_XXXXXXXXXX.p8 | gh secret set APPLE_API_KEY --repo Lightmaster00/borne
   gh secret set APPLE_API_KEY_ID --repo Lightmaster00/borne --body XXXXXXXXXX
   gh secret set APPLE_API_ISSUER --repo Lightmaster00/borne --body <issuer id>
   ```

   Then delete the `.p12` and `.p8` copies you no longer need.

From the next build, the macos job signs the app with the hardened runtime
([`packaging/macos/Borne.entitlements`](../packaging/macos/Borne.entitlements)), sends it to
Apple's notary service, staples the ticket and checks it with `spctl`. A refusal stops the build;
`xcrun notarytool log <submission id>` (with the same key) gives Apple's reasons. Without
`MACOS_CERTIFICATE` the app keeps its ad hoc signature.

## Windows: SignPath Foundation

Free for open-source projects. The certificate is issued to SignPath Foundation, which then
appears as the publisher.

1. Apply at [signpath.org](https://signpath.org). The project meets the
   [conditions](https://signpath.org/terms): an OSI license (GPL-3.0-or-later), builds made only
   by GitHub Actions from this public repository, product name and version in both programs
   (`core/build.rs`, `ui/launcher/borne-ui.rc.in`), and the
   [code signing policy](../CODE_SIGNING_POLICY.md) with its privacy section, linked from the
   README. Turn on two-factor authentication on GitHub and SignPath first.
2. Once accepted, in SignPath: install the SignPath GitHub App on the repository, create the
   project `borne` linked to it, set its default artifact configuration to
   [`packaging/windows/signpath-artifact.xml`](../packaging/windows/signpath-artifact.xml), and keep
   the `release-signing` policy with yourself as approver. Create a CI user with submitter rights
   on that policy and an API token for it.
3. Add the secret and variable:

   ```
   gh secret set SIGNPATH_API_TOKEN --repo Lightmaster00/borne
   gh variable set SIGNPATH_ORGANIZATION_ID --repo Lightmaster00/borne --body <organization id>
   ```

   `SIGNPATH_PROJECT_SLUG` and `SIGNPATH_SIGNING_POLICY` (variables) change the project and
   policy names if they differ from `borne` and `release-signing`.

From the next tag, the windows job uploads the package, waits up to an hour for your approval in
SignPath (it emails you), checks that both programs came back with a valid signature and runs its
tests on them. Development builds are not sent: each request needs an approval.
