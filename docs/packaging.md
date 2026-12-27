# Scoop and WinGet

From the first release after v0.0.5 on, every release carries the files that let people install ClawdStage, the icon by the clock, with one command. `scripts/packages.mjs` writes them in `release.yml` and checks them against the program and `SHA256SUMS.txt` before anything is published.

| File | For |
|---|---|
| `clawdstage.scoop.json` | Scoop |
| `yilmaz-mert.ClawdStage.yaml`, `….installer.yaml`, `….locale.en-US.yaml`, `….locale.tr-TR.yaml` | WinGet, manifest schema 1.9.0 |

The release does not hand them in anywhere. That is done by hand, as below. Do not put the commands for users into the README before they work.

## Scoop

A bucket is a public Git repository with a folder `bucket`.

Once:

1. Make a public repository, for example `yilmaz-mert/scoop-bucket`.
2. Put `clawdstage.scoop.json` of the newest release into it as `bucket/clawdstage.json`. The name of the file is the name of the app: unchanged, it would be installed as `clawdstage.scoop`.

People then install it with

```powershell
scoop bucket add yilmaz-mert https://github.com/yilmaz-mert/scoop-bucket
scoop install yilmaz-mert/clawdstage
```

For every new release, replace `bucket/clawdstage.json` with the new file. Scoop can also do it itself: `checkver` and `autoupdate` in the file find the newest release and its checksum. With Scoop installed, in a copy of the bucket:

```powershell
& "$(scoop prefix scoop)\bin\checkver.ps1" -App clawdstage -Dir .\bucket -Update
```

## WinGet

The manifests live in [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs), one folder for each version. For the first version and every later one:

1. Fork the repository, or bring your fork up to date, and make a branch.
2. Put the four YAML files of the release into `manifests/y/yilmaz-mert/ClawdStage/<version>/`. Leave the folders of older versions alone.
3. Check them. The second command installs the program on your PC, and needs `winget settings --enable LocalManifestFiles` once, as administrator.

   ```powershell
   winget validate --manifest manifests\y\yilmaz-mert\ClawdStage\<version>
   winget install --manifest manifests\y\yilmaz-mert\ClawdStage\<version>
   ```

4. Open a pull request with nothing but this one version in it. Microsoft's checks run by themselves, and a person looks at a new package. The program is not signed, so the scan can take longer or ask questions.

Once it is merged:

```powershell
winget install yilmaz-mert.ClawdStage
```

If winget-pkgs stops taking schema 1.9.0, change `SCHEMA` in `scripts/packages.mjs`, and the tests with it.

## What users should know

- Before an update or an uninstall, quit ClawdStage from its menu. Windows does not replace or delete a program that is running.
- Before an uninstall, also switch off "start with Windows" in the menu. Neither Scoop nor WinGet knows of that entry.
- Scoop puts "ClawdStage" into the Start menu. WinGet makes no shortcut for a program without an installer: people start it with `clawdstage` in a new terminal, and can switch on "start with Windows" from there on.
