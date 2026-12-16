# GitHub Setup & Repository Upload Guide

This guide covers preparing the local repository, creating the empty GitHub repository manually,
configuring the remote, pushing the first commit, normal development, and triggering releases.

> **Important:** Voxen tooling does not push anything automatically. All `git push` commands below
> are intended to be run manually by the repository owner. No remote URL has been invented or
> configured by the automation.

## 1. Current repository state

The local project already has a `.git` directory on branch `master` (created before this task).
No `git init` was run, no history was rewritten, and no remote was configured automatically.
See `docs/GITHUB_RELEASE_SETUP_REPORT.md` for the exact state and initial commit details.

Check the state at any time:

```powershell
git status
git branch --show-current
git remote -v
git log --oneline -5
git rev-parse --show-toplevel
```

## 2. Create the empty GitHub repository

1. Sign in to GitHub and create a **new empty repository** named `Voxen`.
2. Do **not** initialize it with a README, `.gitignore`, or license (the local repository already
   has those files).
3. Copy the repository HTTPS URL shown by GitHub, for example:
   `https://github.com/<USERNAME>/Voxen.git`

## 3. Configure `origin` (only after you have the URL)

If no remote exists (`git remote -v` prints nothing), add `origin` using the real URL you created:

```powershell
git remote add origin https://github.com/<USERNAME>/Voxen.git
git remote -v
```

If `origin` already exists, inspect it first; do not overwrite an existing remote without
confirming its URL:

```powershell
git remote -v
# If it is wrong and you intend to change it:
# git remote set-url origin https://github.com/<USERNAME>/Voxen.git
```

## 4. Initial upload

The initial commit has been prepared locally on `master` after staging review. Push it once:

```bash
git push -u origin master
```

Do not use `git push --force` and do not push tags until you intentionally create a release tag.

## 5. Normal development workflow

```bash
git add .
git commit -m "Describe changes"
git push origin master
```

Before pushing changes:

```powershell
npm run test:scripts
npm run version:check
powershell -ExecutionPolicy Bypass -File scripts/check.ps1
```

Rules:

- Never commit model weights, datasets, audio recordings, personal paths, secrets, certificates,
  or signing keys (they are covered by `.gitignore`).
- Keep `package-lock.json` and `src-tauri/Cargo.lock` committed.
- Preserve existing phase reports, research results, validation procedures, and license notices.
- Do not force-push or rewrite `master` history.

## 6. Creating a release

Version manifests must match the intended tag before tagging. To bump a later version:

```bash
npm run version:set -- 0.2.0
git add package.json package-lock.json src-tauri/Cargo.toml src-tauri/Cargo.lock src-tauri/tauri.conf.json
git commit -m "Release v0.2.0"
git push origin master
```

Create and push the release tag manually:

```bash
git tag v0.1.0
git push origin v0.1.0
```

Later releases:

```bash
git tag v0.2.0
git push origin v0.2.0
```

Pushing a tag matching `v*` triggers the automated Windows release workflow
(`.github/workflows/release.yml`). The workflow validates the tag format and manifest versions,
runs all checks, stages the verified NeMo runtime, builds the Windows x64 NSIS installer, verifies
the payload/architecture/checksum, and creates the GitHub Release with:

- `Voxen_<version>_x64-setup.exe`
- `SHA256SUMS.txt`

Prerelease tags such as `v0.1.0-beta.1` and `v0.1.0-rc.1` are accepted and published as
prereleases. Malformed tags fail the workflow before any build/release.

See [Release Guide](RELEASE_GUIDE.md) for the full release procedure and failure recovery.

## 7. Inspecting workflow runs and releases

- Open your repository on GitHub → **Actions**.
- Select **Windows CI** for push/pull-request quality checks (no installer).
- Select **Windows Release** for tag-triggered runs; open the run to inspect step logs and summary.
- Open **Releases** to view the published release and downloaded assets.

## 8. Failure recovery summary

If a workflow fails:

1. Open the failed run in GitHub → Actions and read the failed step. The release workflow writes a
   failure summary and attempts to delete an unpublished draft release.
2. Fix the cause locally, run `scripts/check.ps1` and local NSIS verification, commit and push to
   `master` if needed.
3. If the tag points to an old commit and no release was published, delete the remote tag and
   re-tag the fixed commit (only before a successful public release; never move a published tag):

   ```bash
   git push origin :refs/tags/v0.1.0
   git tag -f v0.1.0
   git push origin v0.1.0
   ```

4. If a **published** release already exists for the tag, the workflow deliberately fails rather
   than overwriting it. Create a new patch version (for example `v0.1.1`) using the version
   synchronization workflow; do not delete/rewrite a public release casually.
5. If a draft release was left behind, delete the draft in GitHub → Releases (or
   `gh release delete v0.1.0`) before retrying.
