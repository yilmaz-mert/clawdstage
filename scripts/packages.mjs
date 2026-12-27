#!/usr/bin/env node
/**
 * What Scoop and WinGet need to know to install ClawdStage, the icon by the clock (docs/packaging.md).
 *
 *   node scripts/packages.mjs write <tag> <folder>
 *     Describes the program in <folder>, which has to be the one in its SHA256SUMS.txt.
 *   node scripts/packages.mjs check <tag> <folder>
 *     The descriptions in <folder> are those of this program and version. To be run before anything is
 *     published.
 *
 * Nothing here is sent to Scoop or WinGet: that is done by hand.
 */
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { workspaceVersion } from "./release-manifest.mjs";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const OWNER = "https://github.com/yilmaz-mert";
const HOME = `${OWNER}/clawdstage`;
/** The LICENSE itself does not say that the pictures are not under it. */
const LICENCE = `${HOME}#licence`;
const PROGRAM = "clawdstage-x86_64-pc-windows-msvc.exe";
const SUMS = "SHA256SUMS.txt";
const ID = "yilmaz-mert.ClawdStage";
/** Of the manifests for WinGet. */
const SCHEMA = "1.9.0";

const SUMMARY = "Shows what Claude Code is doing as an animated Discord Rich Presence card.";
const TEXTS = {
  "en-US": {
    summary: SUMMARY,
    description: [
      "An icon by the clock that shows on your Discord profile what Claude Code is doing. You choose what is on the card and which projects never appear. Prompts, commands and file contents are never stored or published.",
      "Start it with the command clawdstage. It needs the Discord app for Windows. Before you update or uninstall it, quit it from the menu of its icon.",
      "Unofficial fan project, not connected with Anthropic or Discord.",
    ],
  },
  "tr-TR": {
    summary: "Claude Code'un ne yaptığını hareketli bir Discord Rich Presence kartında gösterir.",
    description: [
      "Claude Code'un ne yaptığını Discord profilinizde gösteren, saatin yanında duran bir simge. Kartta ne görüneceğini ve hangi projelerin hiç görünmeyeceğini siz seçersiniz. İstemler, komutlar ve dosya içerikleri hiçbir zaman saklanmaz ya da yayımlanmaz.",
      "clawdstage komutuyla başlatın. Windows için Discord uygulaması gerekir. Güncellemeden ya da kaldırmadan önce simgesinin menüsünden kapatın.",
      "Resmî olmayan bir hayran projesidir; Anthropic ya da Discord ile bağlantısı yoktur.",
    ],
  },
};

/** The checksum of the program, which has to be the published one too. */
function checksum(read) {
  const bytes = read(PROGRAM);
  if (bytes.length === 0) throw new Error(`${PROGRAM} has 0 bytes`);
  const listed = read(SUMS)
    .toString("utf8")
    .split("\n")
    .map((line) => line.split("  "))
    .filter(([, name]) => name === PROGRAM);
  if (listed.length !== 1) throw new Error(`expected ${PROGRAM} once in ${SUMS}, found ${listed.length}`);
  const sha256 = createHash("sha256").update(bytes).digest("hex");
  if (listed[0][0] !== sha256) throw new Error(`the checksum of ${PROGRAM} is ${sha256}, ${SUMS} says otherwise`);
  return sha256;
}

/** What stands behind the # is the name Scoop gives the file. */
function scoop(version, sha256) {
  const url = (version) => `${HOME}/releases/download/v${version}/${PROGRAM}#/clawdstage.exe`;
  const content = {
    version,
    description: SUMMARY,
    homepage: HOME,
    license: { identifier: "MIT", url: LICENCE },
    notes: [
      "Before you update or uninstall ClawdStage, quit it from the menu of its icon by the clock.",
      'Before you uninstall it, also switch off "start with Windows" there.',
    ],
    architecture: { "64bit": { url: url(version), hash: sha256 } },
    bin: "clawdstage.exe",
    shortcuts: [["clawdstage.exe", "ClawdStage"]],
    checkver: "github",
    autoupdate: { architecture: { "64bit": { url: url("$version") } }, hash: { url: `$baseurl/${SUMS}` } },
  };
  return `${JSON.stringify(content, null, 4)}\n`;
}

/** `lines` are YAML already. The texts above need no quotes in it. */
function winget(kind, version, lines) {
  return [
    `# yaml-language-server: $schema=https://aka.ms/winget-manifest.${kind}.${SCHEMA}.schema.json`,
    "",
    `PackageIdentifier: ${ID}`,
    `PackageVersion: ${version}`,
    ...lines,
    `ManifestType: ${kind}`,
    `ManifestVersion: ${SCHEMA}`,
    "",
  ].join("\n");
}

function locale(kind, language, version) {
  const { summary, description } = TEXTS[language];
  return winget(kind, version, [
    `PackageLocale: ${language}`,
    "Publisher: yilmaz-mert",
    `PublisherUrl: ${OWNER}`,
    `PublisherSupportUrl: ${HOME}/issues`,
    "PackageName: ClawdStage",
    `PackageUrl: ${HOME}`,
    "License: MIT",
    `LicenseUrl: ${HOME}/blob/v${version}/README.md#licence`,
    `ShortDescription: ${summary}`,
    "Description: |-",
    ...description.map((line) => `  ${line}`),
    // Only the default language has one.
    ...(kind === "defaultLocale" ? ["Moniker: clawdstage"] : []),
    "Tags:",
    ...["claude-code", "discord", "rich-presence", "system-tray"].map((tag) => `- ${tag}`),
    `ReleaseNotesUrl: ${HOME}/releases/tag/v${version}`,
  ]);
}

/** The files by name. `read` gives the bytes of a file of the release. */
export function packages({ version, read }) {
  const sha256 = checksum(read);
  return {
    "clawdstage.scoop.json": scoop(version, sha256),
    [`${ID}.yaml`]: winget("version", version, ["DefaultLocale: en-US"]),
    [`${ID}.installer.yaml`]: winget("installer", version, [
      "InstallerType: portable",
      "Commands:",
      "- clawdstage",
      "Installers:",
      "- Architecture: x64",
      `  InstallerUrl: ${HOME}/releases/download/v${version}/${PROGRAM}`,
      `  InstallerSha256: ${sha256.toUpperCase()}`,
    ]),
    [`${ID}.locale.en-US.yaml`]: locale("defaultLocale", "en-US", version),
    [`${ID}.locale.tr-TR.yaml`]: locale("locale", "tr-TR", version),
  };
}

/** Throws unless the files beside the program are what `packages` makes of it. */
export function check({ version, read }) {
  for (const [name, text] of Object.entries(packages({ version, read }))) {
    if (!read(name).equals(Buffer.from(text))) throw new Error(`${name} does not describe this ${PROGRAM}`);
  }
}

function main([command, tag, folder, ...rest]) {
  if (!["write", "check"].includes(command) || !tag || !folder || rest.length > 0) {
    throw new Error("usage: packages.mjs write|check <tag> <folder>");
  }
  const read = (file) => readFileSync(join(folder, file));
  const version = workspaceVersion(readFileSync(join(ROOT, "Cargo.toml"), "utf8"));
  if (tag !== `v${version}`) throw new Error(`the tag is ${tag}, but Cargo.toml says ${version}`);
  if (command === "write") {
    for (const [name, text] of Object.entries(packages({ version, read }))) writeFileSync(join(folder, name), text);
    console.log(`manifests for Scoop and WinGet, ${version}`);
  } else {
    check({ version, read });
    console.log(`manifests for Scoop and WinGet, ${version}: they describe this program`);
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    main(process.argv.slice(2));
  } catch (error) {
    console.error(`packages: ${error instanceof Error ? error.message : error}`);
    process.exit(1);
  }
}
