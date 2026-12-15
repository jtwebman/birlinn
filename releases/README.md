# Manual alpha releases

The [release workflow](../.github/workflows/release.yml) runs only when a maintainer starts it. Pushes and tags have no release effect. The site is deployed separately.

1. Update the version in the core, Rune adapter, CLI, Lab and Android Gradle manifest. Update lockfiles and alpha labels. Write `releases/vX.Y.Z.md` including download instructions and known limitations.
2. Select **Actions → Alpha release → Run workflow**. Leave **Publish** unchecked to build and test only. Artifacts are available for seven days.
3. When ready to publish, select `main`, check **Publish** and run the workflow. The job uses the commit selected at dispatch and refuses to reuse a tag. It creates a GitHub prerelease with the source, eight Lab and CLI artifacts and SHA-256 checksums. It does not publish crates or submit to any app store.
4. Check the release links, confirm the tag resolves to the tested commit, verify the checksums and try the downloads.

A fresh Android test key is generated on the build runner. The two APKs in the same run share a signature. This process is for alpha testing only. Windows and macOS distribution certificates, permanent Android signing keys and Apple provisioning are outside the workflow.
