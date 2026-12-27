const $ = (id) => document.getElementById(id);

const SCENES = ["live", "thinking", "coding", "exploring", "terminal", "swarm", "waiting", "reporting", "idle"];
const STAYS = [10, 20, 60, 120];

const TEXTS = await (await fetch("/texts.json")).json();
// The first of the browser's languages that we speak.
const BROWSER = navigator.languages.map((name) => name.slice(0, 2).toLowerCase()).find((name) => name in TEXTS) ?? "en";

// The key comes behind the # and does not stay in the address bar or the history.
if (location.hash.length > 1) {
  sessionStorage.setItem("key", location.hash.slice(1));
  history.replaceState(null, "", "/");
}

let state = null;
let scene = null;
// A higher number is a new picture, so it also has to grow from one visit to the next.
const seconds = () => Math.floor(Date.now() / 1000);
let turn = seconds();
let asked = 0;
let waiting = 0;
let saving = 0;
let drawn = {};
let language = BROWSER;
// The fields of the user's own button hold something that was not saved.
let unsaved = false;
// That button is switched on, but has no address to lead to yet.
let opened = false;
// Only the last attempt to save it counts.
let attempt = 0;
// The address that the text of that button was last held against.
let named = null;

async function call(path, options = {}) {
  const headers = { Authorization: `Bearer ${sessionStorage.getItem("key") ?? ""}` };
  const response = await fetch(path, { ...options, headers, signal: AbortSignal.timeout(5000) });
  if (response.status === 401 || response.status === 403) throw new Error("locked");
  const answer = await response.json();
  if (!response.ok) throw new TypeError(answer?.code ? t(`error.${answer.code}`) : answer?.error);
  return answer;
}

function stopped(why) {
  $("page").hidden = true;
  $("stopped").hidden = false;
  text($("stopped"), why);
}

async function refresh() {
  const mine = ++asked;
  waiting += 1;
  const skin = scene && scene !== "live" ? scene : "coding";
  try {
    const answer = await call(`/api/state/${skin}/${turn}`);
    // Something newer is on its way, or a change that this answer does not know of.
    if (mine !== asked || saving) return;
    state = answer;
    scene ??= state.live ? "live" : "coding";
    $("stopped").hidden = true;
    $("page").hidden = false;
    draw();
  } catch (error) {
    if (mine !== asked) return;
    if (error.message === "locked") {
      stopped(t("expired"));
    } else if (error instanceof TypeError && !state) {
      stopped(t("silent"));
    } else {
      stopped(t("stopped"));
    }
  } finally {
    waiting -= 1;
  }
}

async function change(what) {
  saving += 1;
  let done = false;
  try {
    await call("/api/change", { method: "POST", body: JSON.stringify(what) });
    $("toast").hidden = true;
    done = true;
  } catch (error) {
    text($("toast"), error.message === "locked" ? t("expired") : t("notSaved", { why: error.message }));
    $("toast").hidden = false;
  }
  saving -= 1;
  await refresh();
  return done;
}

/* Drawing. Texts only ever go in as text. */

function t(key, values = {}) {
  return TEXTS[language][key].replace(/\{(\w+)\}/g, (_, name) => values[name]);
}

function duration(seconds) {
  if (seconds < 60 || seconds % 60) return t("seconds", { n: seconds });
  return seconds === 60 ? t("minute") : t("minutes", { n: seconds / 60 });
}

function speak(name) {
  language = name;
  document.documentElement.lang = name;
  document.title = t("title");
  for (const element of document.querySelectorAll("[data-text]")) text(element, t(element.dataset.text));
  for (const element of document.querySelectorAll("[data-label]")) element.ariaLabel = t(element.dataset.label);
  for (const option of document.querySelectorAll("[data-number] option")) text(option, duration(Number(option.value)));
  for (const option of $("idle").options) if (option.value !== "0") text(option, duration(60 * option.value));
  $("app").placeholder = t("appPlaceholder");
  // The lists have texts of their own.
  drawn = {};
}

function text(element, value) {
  if (element.textContent !== value) element.textContent = value;
}

function make(tag, attributes, ...children) {
  const element = document.createElement(tag);
  Object.assign(element, attributes);
  element.append(...children);
  return element;
}

// A list is only built again when it changed, or the keyboard would lose its place.
function list(id, items, build) {
  const now = JSON.stringify(items);
  if (drawn[id] === now) return;
  drawn[id] = now;
  const at = $(id).contains(document.activeElement) ? document.activeElement.ariaLabel : null;
  $(id).replaceChildren(...items.map(build));
  // Never to another entry: the next key would hide the wrong project.
  if (at) ([...$(id).querySelectorAll("button")].find((button) => button.ariaLabel === at) ?? $("entry")).focus();
}

function draw() {
  const { settings } = state;
  const spoken = settings.language ?? BROWSER;
  if (spoken !== language) speak(spoken);
  const card = scene === "live" ? state.live : state.example;
  $("stage").classList.toggle("empty", !card);
  if (card) drawCard(card);
  text($("status"), status());
  text($("pause"), state.paused ? t("resume") : t("pause"));
  $("another").hidden = scene === "live";
  document.querySelector(`[name="scene"][value="${scene}"]`).checked = true;

  $("problems").hidden = state.problems.length === 0;
  text(
    $("problems"),
    t("problems", { list: state.problems.map((name) => t(`problem.${name}`)).join(", ") }),
  );

  for (const input of document.querySelectorAll("[data-setting]")) {
    const value = settings[input.dataset.setting];
    if (input.type === "checkbox") {
      input.checked = value;
    } else {
      if (![...input.options].some((option) => option.value === String(value))) {
        input.add(new Option(duration(value), value));
      }
      input.value = value;
    }
  }
  const idle = settings.hideIdleMinutes ?? 0;
  if (![...$("idle").options].some((option) => option.value === String(idle))) {
    $("idle").add(new Option(duration(60 * idle), idle));
  }
  $("idle").value = idle;
  $("autostart-row").hidden = state.autostart === null;
  $("autostart").checked = state.autostart;
  $("language").value = settings.language ?? "";
  // Not while it is being typed.
  if (document.activeElement !== $("app")) $("app").value = settings.discordClientId ?? "";
  const page = settings.projectButton && (settings.showProject ? state.projectPage : "nameless");
  $("project-page").hidden = !page;
  if (page) text($("project-page"), page === "nameless" ? t("needsName") : t(`projectPage.${page}`));
  if (!unsaved && settings.customButtonUrl) opened = false;
  $("own").checked = settings.customButton || opened;
  $("own-fields").hidden = !$("own").checked;
  $("own-unsaved").hidden = !unsaved || saving > 0;
  // The address may have been saved elsewhere.
  if (!unsaved) named = null;
  for (const [id, value] of [["own-label", settings.customButtonLabel], ["own-url", settings.customButtonUrl]]) {
    const field = $(id);
    const typing = document.activeElement === field && field.value !== (field.dataset.drawn ?? "");
    if (unsaved || typing) continue;
    if (field.value !== (value ?? "")) field.value = value ?? "";
    field.dataset.drawn = field.value;
  }

  list("entries", settings.stealth, (entry) =>
    item(entry, "", t("unhide"), { unhide: entry }));
  const open = state.projects.filter((project) => !project.hidden);
  $("seen").hidden = open.length === 0;
  list("projects", open, ({ name, path }) => item(name, path, t("hide"), { hide: path }));
}

function item(name, path, action, what) {
  const label = make("span", {}, make("b", { textContent: name }));
  if (path) label.append(make("small", { textContent: path }));
  const button = make("button", { type: "button", textContent: action, onclick: () => change(what) });
  button.ariaLabel = `${action}: ${path || name}`;
  return make("li", {}, label, button);
}

function status() {
  if (scene !== "live") return t("status.example");
  if (!state.live && state.delivery === "onItsWay") return t("status.leaving");
  if (state.paused) return t("status.paused");
  if (!state.live) return t("status.nothing");
  return t(`status.${state.delivery}`);
}

function drawCard(card) {
  text($("kind"), card.type === 3 ? t("watching") : t("playing"));
  text($("name"), state.settings.discordClientId ? t("yourApp") : "ClawdStage");
  text($("words"), card.details ?? "");
  const picture = card.assets?.large_image ?? "";
  if ($("picture").getAttribute("src") !== picture) $("picture").src = picture;
  $("picture").alt = card.assets?.large_text ?? "";

  const where = card.state ?? "";
  if ($("where").textContent !== where) {
    const parts = where.split(" · ");
    $("where").replaceChildren(
      ...parts.flatMap((part, index) => {
        const span = make("span", { textContent: part });
        span.dataset.part = /^\d+ agents$/.test(part)
          ? "agents"
          : index === 0 && state.settings.showProject ? "project" : "place";
        return index ? [" · ", span] : [span];
      }),
    );
  }
  // Only to look at.
  list("buttons", card.buttons ?? [], ({ label, url }) => {
    const button = make("span", { textContent: label, title: url });
    button.dataset.part = "buttons";
    return button;
  });
  tick();
}

function tick() {
  const card = scene === "live" ? state?.live : state?.example;
  const start = card?.timestamps?.start;
  if (!start) return text($("timer"), "");
  const seconds = Math.max(0, Math.floor((Date.now() - start) / 1000));
  const two = (value) => String(value).padStart(2, "0");
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor(seconds / 60) % 60;
  text($("timer"), `${hours ? `${hours}:${two(minutes)}` : minutes}:${two(seconds % 60)}`);
}

/* Controls */

for (const value of SCENES) {
  const input = make("input", { type: "radio", name: "scene", value });
  input.addEventListener("change", () => {
    scene = value;
    refresh();
  });
  const name = make("span", {});
  name.dataset.text = `scene.${value}`;
  $("scenes").append(make("label", {}, input, name));
}
for (const value of STAYS) document.querySelector("[data-number]").add(new Option("", value));
speak(BROWSER);

for (const input of document.querySelectorAll("[data-setting]")) {
  input.addEventListener("change", () => {
    const value = input.type === "checkbox"
      ? input.checked
      : "number" in input.dataset ? Number(input.value) : input.value;
    // The other examples have a single agent, and the change would not be seen.
    if (input.dataset.setting === "showAgents" && scene !== "live") scene = "swarm";
    change({ settings: { [input.dataset.setting]: value } });
  });
}

for (const row of document.querySelectorAll("main [data-look]")) {
  const look = () => { $("stage").dataset.look = row.dataset.look; };
  const leave = () => { delete $("stage").dataset.look; };
  row.addEventListener("pointerenter", look);
  row.addEventListener("pointerleave", leave);
  row.addEventListener("focusin", look);
  row.addEventListener("focusout", leave);
}

$("another").addEventListener("click", () => {
  turn = Math.max(turn + 1, seconds());
  refresh();
});
$("pause").addEventListener("click", () => change({ paused: !state.paused }));
$("autostart").addEventListener("change", (event) => change({ autostart: event.target.checked }));
$("language").addEventListener("change", (event) => change({ settings: { language: event.target.value || null } }));
$("idle").addEventListener("change", (event) => change({ settings: { hideIdleMinutes: Number(event.target.value) } }));
$("app").addEventListener("change", (event) => change({ settings: { discordClientId: event.target.value.trim() || null } }));

// As the browser would send it, in the letters Discord accepts. What is no address is left for the program to refuse.
function address(value) {
  try {
    return new URL(value).href.replace(/[^\w\-.~:/?#@!$&'()*+,;=%]/g, (letter) => encodeURIComponent(letter));
  } catch {
    return value;
  }
}

// The text for an address, in English on every card: everybody sees it.
function nameFor(value) {
  try {
    const { protocol, hostname } = new URL(value);
    if (protocol !== "https:") return "";
    return /^(www\.)?github\.com$/.test(hostname) ? "My GitHub" : "My website";
  } catch {
    return "";
  }
}

// Only in place of nothing or of the text for the address before. Any other is the user's.
function nameOwn() {
  const label = $("own-label").value.trim();
  const before = named ?? state.settings.customButtonUrl;
  named = $("own-url").value.trim();
  if (!label || label === nameFor(before)) $("own-label").value = nameFor(named);
}

async function saveOwn() {
  const customButtonLabel = $("own-label").value.trim();
  const customButtonUrl = address($("own-url").value.trim());
  const mine = ++attempt;
  unsaved = true;
  // There is no button without an address. Without a text as well, the one from before is forgotten.
  if (customButtonUrl || !customButtonLabel) {
    opened = true;
    const saved = await change({
      settings: { customButton: customButtonUrl !== "", customButtonLabel, customButtonUrl },
    });
    if (mine !== attempt) return;
    unsaved = !saved;
    if (saved && customButtonUrl) opened = false;
  }
  $("own-unsaved").hidden = !unsaved;
}
$("own-label").addEventListener("change", saveOwn);
$("own-url").addEventListener("change", () => {
  nameOwn();
  saveOwn();
});
$("own").addEventListener("change", (event) => {
  opened = event.target.checked;
  if (!opened) {
    attempt += 1;
    unsaved = false;
    return change({ settings: { customButton: false } });
  }
  $("own-fields").hidden = false;
  if (!$("own-url").value.trim()) return $("own-url").focus();
  nameOwn();
  return saveOwn();
});
$("add").addEventListener("submit", async (event) => {
  event.preventDefault();
  if (await change({ hide: $("entry").value })) $("entry").value = "";
});

document.addEventListener("visibilitychange", () => document.hidden || refresh());
// One question at a time: a stopped program takes the browser seconds to notice.
setInterval(() => document.hidden || saving || waiting || refresh(), 1000);
setInterval(tick, 500);
refresh();
