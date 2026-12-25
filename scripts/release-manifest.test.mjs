import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { CONTRACT, assetFolder, check, manifest, verifySignature, workspaceVersion } from "./release-manifest.mjs";

const own = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

const VERSION = "1.2.3";
const ASSETS = "https://cdn.jsdelivr.net/gh/yilmaz-mert/clawdstage@assets-v1.0/assets/v1/";
const RELEASE = "https://github.com/yilmaz-mert/clawdstage/releases/download/v1.2.3";
const PROGRAM = "clawdstage-cli-x86_64-pc-windows-msvc.exe";

// Signed once by `tauri signer sign --app-version 1.2.3 clawdstage.json` of @tauri-apps/cli 2.13.1, with a key
// made for this test. Its private half is deleted.
const PUBLIC_KEY =
  "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDc5MTA4NUE4RDlGMUNBN0MKUldSOHl2SFpxSVVRZWVyK3lCQk1aOFl3Wmk3M0ptT3JmdmpBQ1g5V1BUSXdCaE5rL2psVmw1OFoK";
const OTHER_KEY =
  "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDBDMzA3NkI4N0RCODAyRTIKUldUaUFyaDl1SFl3RExOdW1mSElEdCtsa0NBbGwrNlFab3g5ai9vQTJSR20zRm50TkpkZ1RHcUMK";
const SIGNATURE =
  "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVSOHl2SFpxSVVRZWZ1WTNwL3g3azlneXRydXNPT2NPeUx5bTlYNGYxYm5vaS9FZEFFOVZHR3dhV3FBNFBYdytyd1B2dTBLbWNqVE5URlYwQlNUYkdNOEp0Q3R4c1hVT0FRPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk4MjA5MjUwCWZpbGU6Y2xhd2RzdGFnZS5qc29uCXZlcnNpb246MS4yLjMKc0Y0cGdPZGx3RTdNVUM2N2hELyt6eGZXSmZLVjBiSlNuWE03MTVGQXRhbk1BenMvNjBHVEp0ME1aSjl2ZU1pOGd6YWZqb1hiQUFVTHNDSkdJTnhwQmc9PQo=";

const FILES = {
  [PROGRAM]: "a program\n",
  "THIRD-PARTY-LICENSES.txt": "licences\n",
  "RUST-STANDARD-LIBRARY-LICENSES.html": "<p>more licences\n",
};
const reader = (files) => (name) => {
  if (!(name in files)) throw new Error(`no ${name}`);
  return Buffer.from(files[name]);
};
const written = (files = FILES) => manifest({ version: VERSION, assets: ASSETS, read: reader(files) });
const RELEASED = { ...FILES, "clawdstage.json": written(), "clawdstage.json.sig": SIGNATURE };
const checked = (files = {}, other = {}) =>
  check({ version: VERSION, assets: ASSETS, publicKey: PUBLIC_KEY, read: reader({ ...RELEASED, ...files }), ...other });

test("the manifest has the very form Vanta Deck reads", () => {
  // The checksums are those of sha256sum.
  const expected = {
    contract: 1,
    version: VERSION,
    assets: ASSETS,
    program: {
      name: "clawdstage-cli.exe",
      url: `${RELEASE}/${PROGRAM}`,
      sha256: "8c304c3a2ac9924f351532af4cc90c1b6198e9cc578d70a6bca945c7300116a8",
      size: 10,
    },
    licences: [
      {
        name: "THIRD-PARTY-LICENSES.txt",
        url: `${RELEASE}/THIRD-PARTY-LICENSES.txt`,
        sha256: "c0f63a662d59e69e40a4f0d481d247395d7e3e5681fa04e015bea8ea6f6b5ad1",
        size: 9,
      },
      {
        name: "RUST-STANDARD-LIBRARY-LICENSES.html",
        url: `${RELEASE}/RUST-STANDARD-LIBRARY-LICENSES.html`,
        sha256: "c558872fb6c1a4923da61147d68cb17fdba5c68ccf5d411056ba8a9958161d72",
        size: 17,
      },
    ],
  };
  assert.equal(written().toString("utf8"), `${JSON.stringify(expected, null, 2)}\n`);
});

test("files that are missing, empty or too large for Vanta Deck are not described", () => {
  const { [PROGRAM]: _, ...without } = FILES;
  assert.throws(() => written(without), /no clawdstage-cli/);
  assert.throws(() => written({ ...FILES, [PROGRAM]: "" }), /has 0 bytes/);
  assert.throws(() => written({ ...FILES, [PROGRAM]: Buffer.alloc(32 * 1024 * 1024) }), /has 33554432 bytes/);
  assert.throws(() => manifest({ version: VERSION, assets: "x".repeat(16 * 1024), read: reader(FILES) }), /clawdstage\.json has/);
});

test("a signed release with the files it describes passes", () => {
  checked();
});

test("nothing else does", () => {
  assert.throws(() => checked({ [PROGRAM]: "another program\n" }), /does not describe these files/);
  assert.throws(() => checked({}, { assets: ASSETS.replace("1.0", "2.0") }), /does not describe these files/);
  assert.throws(() => checked({ "clawdstage.json": written({ ...FILES, [PROGRAM]: "bad\n" }) }), /not one of this clawdstage\.json/);
  assert.throws(() => checked({}, { publicKey: OTHER_KEY }), /another key/);
  assert.throws(() => checked({}, { version: "1.2.4" }), /not for version:1\.2\.4/);
  assert.throws(() => checked({ "clawdstage.json.sig": "" }), /not a signature/);
  assert.throws(() => checked({ "clawdstage.json.sig": PUBLIC_KEY }), /not a signature/);
  const { "clawdstage.json.sig": _, ...unsigned } = RELEASED;
  assert.throws(() => check({ version: VERSION, assets: ASSETS, publicKey: PUBLIC_KEY, read: reader(unsigned) }), /no clawdstage\.json\.sig/);
});

test("the signature counts for one file name, and its comment cannot be changed", () => {
  const signed = { bytes: written(), signature: SIGNATURE, publicKey: PUBLIC_KEY, file: "clawdstage.json", version: VERSION };
  verifySignature(signed);
  assert.throws(() => verifySignature({ ...signed, file: "other.json" }), /not for file:other\.json/);
  const text = Buffer.from(SIGNATURE, "base64").toString("utf8");
  const changed = Buffer.from(text.replace("version:1.2.3", "version:1.2.4")).toString("base64");
  assert.throws(() => verifySignature({ ...signed, signature: changed, version: "1.2.4" }), /comment of the signature was changed/);
  assert.throws(() => verifySignature({ ...signed, publicKey: "bm90IGEga2V5" }), /not a public key/);
});

test("the version is that of the workspace, and only x.y.z", () => {
  const toml = (version) => `[workspace]\nversion = "9.9.9"\n\n[workspace.package]\nversion = "${version}"\n\n[other]\nversion = "8.8.8"\n`;
  assert.equal(workspaceVersion(toml("0.10.2")), "0.10.2");
  for (const version of ["1.2", "1.2.3-rc.1", "01.2.3", "v1.2.3", ""]) {
    assert.throws(() => workspaceVersion(toml(version)), /not x\.y\.z/, version);
  }
  assert.throws(() => workspaceVersion('[package]\nversion = "1.2.3"\n'), /found 0/);
});

test("the pictures are where the program has them, in a folder Vanta Deck accepts", () => {
  const rust = (url) => `/// Pinned.\npub const ASSET_BASE_URL: &str =\n    "${url}";\n`;
  assert.equal(assetFolder(rust(ASSETS.slice(0, -1))), ASSETS);
  for (const url of [ASSETS, ASSETS.replace("assets-v1.0", "main").slice(0, -1), "https://example.com/assets/v1"]) {
    assert.throws(() => assetFolder(rust(url)), /would not take/, url);
  }
  assert.throws(() => assetFolder(""), /found 0/);
});

test("this repository can be released", () => {
  const version = workspaceVersion(own("Cargo.toml"));
  const assets = assetFolder(own("crates/clawdstage-core/src/identity.rs"));
  assert.ok(own("crates/clawdstage-core/src/identity.rs").includes(`"${assets.slice(0, -1)}"`));
  manifest({ version, assets, read: reader(FILES) });
  // The key of the releases is a real one: it is read, and is not the one that signed the example.
  const signed = { bytes: written(), signature: SIGNATURE, file: "clawdstage.json", version: VERSION };
  assert.throws(() => verifySignature({ ...signed, publicKey: own("release.pub") }), /another key/);
  assert.ok(own("docs/managed-api.md").includes(`\`contract\` is ${CONTRACT}`), "the document names the same contract");
});
