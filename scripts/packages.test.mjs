import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { check, packages } from "./packages.mjs";

const own = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

const VERSION = "1.2.3";
const PROGRAM = "clawdstage-x86_64-pc-windows-msvc.exe";
const RELEASE = "https://github.com/yilmaz-mert/clawdstage/releases/download/v1.2.3";
// By sha256sum, of "a program\n".
const SUM = "8c304c3a2ac9924f351532af4cc90c1b6198e9cc578d70a6bca945c7300116a8";
const SUMS = `${"1".repeat(64)}  clawdstage-cli-x86_64-pc-windows-msvc.exe
${SUM}  ${PROGRAM}
${"2".repeat(64)}  RUST-STANDARD-LIBRARY-LICENSES.html
${"3".repeat(64)}  THIRD-PARTY-LICENSES.txt
`;

const FILES = { [PROGRAM]: "a program\n", "SHA256SUMS.txt": SUMS };
const reader = (files) => (name) => {
  if (!(name in files)) throw new Error(`no ${name}`);
  return Buffer.from(files[name]);
};
const written = (files = {}, version = VERSION) => packages({ version, read: reader({ ...FILES, ...files }) });
const SCOOP = "clawdstage.scoop.json";
const WINGET = "yilmaz-mert.ClawdStage";

test("five files are made", () => {
  assert.deepEqual(Object.keys(written()), [
    SCOOP,
    `${WINGET}.yaml`,
    `${WINGET}.installer.yaml`,
    `${WINGET}.locale.en-US.yaml`,
    `${WINGET}.locale.tr-TR.yaml`,
  ]);
});

test("the manifest for Scoop installs this version and finds the next one", () => {
  const expected = {
    version: "1.2.3",
    description: "Shows what Claude Code is doing as an animated Discord Rich Presence card.",
    homepage: "https://github.com/yilmaz-mert/clawdstage",
    // The pictures inside are not under it, which the README says.
    license: { identifier: "MIT", url: "https://github.com/yilmaz-mert/clawdstage#licence" },
    notes: [
      "Before you update or uninstall ClawdStage, quit it from the menu of its icon by the clock.",
      "Before you uninstall it, also switch off \"start with Windows\" there.",
    ],
    architecture: { "64bit": { url: `${RELEASE}/${PROGRAM}#/clawdstage.exe`, hash: SUM } },
    bin: "clawdstage.exe",
    shortcuts: [["clawdstage.exe", "ClawdStage"]],
    checkver: "github",
    autoupdate: {
      architecture: {
        "64bit": {
          url: `https://github.com/yilmaz-mert/clawdstage/releases/download/v$version/${PROGRAM}#/clawdstage.exe`,
        },
      },
      hash: { url: "$baseurl/SHA256SUMS.txt" },
    },
  };
  assert.equal(written()[SCOOP], `${JSON.stringify(expected, null, 4)}\n`);
});

test("Scoop finds the checksum of the next version where the manifest says", () => {
  const { architecture, hash } = JSON.parse(written()[SCOOP]).autoupdate;
  const [address] = architecture["64bit"].url.split("#/");
  const list = FILES[hash.url.replace("$baseurl/", "")];
  // lib/autoupdate.ps1 of Scoop, with the name of the file filled in.
  const name = address.split("/").at(-1).replaceAll(".", "\\.");
  const line = new RegExp(`([a-fA-F0-9]{32,128})[\\x20\\t]+.*${name}(?:\\s|$)|${name}[\\x20\\t]+.*?([a-fA-F0-9]{32,128})`);
  assert.equal(list?.match(line)?.[1], SUM);
});

test("the manifests for WinGet have the form of schema 1.9.0", () => {
  const files = written();
  const schema = (kind) => `# yaml-language-server: $schema=https://aka.ms/winget-manifest.${kind}.1.9.0.schema.json\n\n`;
  assert.equal(
    files[`${WINGET}.yaml`],
    `${schema("version")}PackageIdentifier: yilmaz-mert.ClawdStage
PackageVersion: 1.2.3
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.9.0
`,
  );
  assert.equal(
    files[`${WINGET}.installer.yaml`],
    `${schema("installer")}PackageIdentifier: yilmaz-mert.ClawdStage
PackageVersion: 1.2.3
InstallerType: portable
Commands:
- clawdstage
Installers:
- Architecture: x64
  InstallerUrl: ${RELEASE}/${PROGRAM}
  InstallerSha256: ${SUM.toUpperCase()}
ManifestType: installer
ManifestVersion: 1.9.0
`,
  );
  assert.equal(
    files[`${WINGET}.locale.en-US.yaml`],
    `${schema("defaultLocale")}PackageIdentifier: yilmaz-mert.ClawdStage
PackageVersion: 1.2.3
PackageLocale: en-US
Publisher: yilmaz-mert
PublisherUrl: https://github.com/yilmaz-mert
PublisherSupportUrl: https://github.com/yilmaz-mert/clawdstage/issues
PackageName: ClawdStage
PackageUrl: https://github.com/yilmaz-mert/clawdstage
License: MIT
LicenseUrl: https://github.com/yilmaz-mert/clawdstage/blob/v1.2.3/README.md#licence
ShortDescription: Shows what Claude Code is doing as an animated Discord Rich Presence card.
Description: |-
  An icon by the clock that shows on your Discord profile what Claude Code is doing. You choose what is on the card and which projects never appear. Prompts, commands and file contents are never stored or published.
  Start it with the command clawdstage. It needs the Discord app for Windows. Before you update or uninstall it, quit it from the menu of its icon.
  Unofficial fan project, not connected with Anthropic or Discord.
Moniker: clawdstage
Tags:
- claude-code
- discord
- rich-presence
- system-tray
ReleaseNotesUrl: https://github.com/yilmaz-mert/clawdstage/releases/tag/v1.2.3
ManifestType: defaultLocale
ManifestVersion: 1.9.0
`,
  );
  assert.equal(
    files[`${WINGET}.locale.tr-TR.yaml`],
    `${schema("locale")}PackageIdentifier: yilmaz-mert.ClawdStage
PackageVersion: 1.2.3
PackageLocale: tr-TR
Publisher: yilmaz-mert
PublisherUrl: https://github.com/yilmaz-mert
PublisherSupportUrl: https://github.com/yilmaz-mert/clawdstage/issues
PackageName: ClawdStage
PackageUrl: https://github.com/yilmaz-mert/clawdstage
License: MIT
LicenseUrl: https://github.com/yilmaz-mert/clawdstage/blob/v1.2.3/README.md#licence
ShortDescription: Claude Code'un ne yaptığını hareketli bir Discord Rich Presence kartında gösterir.
Description: |-
  Claude Code'un ne yaptığını Discord profilinizde gösteren, saatin yanında duran bir simge. Kartta ne görüneceğini ve hangi projelerin hiç görünmeyeceğini siz seçersiniz. İstemler, komutlar ve dosya içerikleri hiçbir zaman saklanmaz ya da yayımlanmaz.
  clawdstage komutuyla başlatın. Windows için Discord uygulaması gerekir. Güncellemeden ya da kaldırmadan önce simgesinin menüsünden kapatın.
  Resmî olmayan bir hayran projesidir; Anthropic ya da Discord ile bağlantısı yoktur.
Tags:
- claude-code
- discord
- rich-presence
- system-tray
ReleaseNotesUrl: https://github.com/yilmaz-mert/clawdstage/releases/tag/v1.2.3
ManifestType: locale
ManifestVersion: 1.9.0
`,
  );
});

test("a program that is not the one in the checksums is not described", () => {
  assert.throws(() => written({ [PROGRAM]: "another program\n" }), /SHA256SUMS\.txt says otherwise/);
  assert.throws(() => written({ [PROGRAM]: "" }), /has 0 bytes/);
  assert.throws(() => written({ "SHA256SUMS.txt": SUMS.replace(`  ${PROGRAM}`, "  other.exe") }), /found 0/);
  assert.throws(() => written({ "SHA256SUMS.txt": SUMS + `${SUM}  ${PROGRAM}\n` }), /found 2/);
  assert.throws(() => packages({ version: VERSION, read: reader({ [PROGRAM]: "a program\n" }) }), /no SHA256SUMS/);
});

test("only the very files made for this version and program pass the check", () => {
  const made = written();
  const checked = (files = {}, version = VERSION) => check({ version, read: reader({ ...FILES, ...made, ...files }) });
  checked();
  for (const name of Object.keys(made)) {
    assert.throws(() => checked({ [name]: `${made[name]} ` }), new RegExp(`${name.replaceAll(".", "\\.")} does not describe`));
    const { [name]: _, ...rest } = made;
    assert.throws(() => check({ version: VERSION, read: reader({ ...FILES, ...rest }) }), /^Error: no /);
  }
  assert.throws(() => checked({}, "1.2.4"), /does not describe/);
  assert.throws(() => checked({ [PROGRAM]: "another program\n" }), /says otherwise/);
});

test("the release has every one of these files, and names the same address as the program", () => {
  const release = own(".github/workflows/release.yml");
  for (const name of Object.keys(written())) assert.ok(release.includes(`dist/${name}`), name);
  assert.ok(own("crates/clawdstage-core/src/identity.rs").includes('"https://github.com/yilmaz-mert/clawdstage"'));
});
