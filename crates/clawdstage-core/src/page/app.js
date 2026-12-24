const $ = (id) => document.getElementById(id);

const SCENES = {
  live: "Right now",
  thinking: "Thinking",
  coding: "Coding",
  exploring: "Exploring",
  terminal: "Terminal",
  swarm: "Agents",
  waiting: "Waiting",
  reporting: "Finished",
  idle: "Idle",
};
const STAYS = { 10: "10 seconds", 20: "20 seconds", 60: "1 minute", 120: "2 minutes" };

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

async function call(path, options = {}) {
  const headers = { Authorization: `Bearer ${sessionStorage.getItem("key") ?? ""}` };
  const response = await fetch(path, { ...options, headers, signal: AbortSignal.timeout(5000) });
  if (response.status === 401 || response.status === 403) throw new Error("locked");
  const answer = await response.json();
  if (!response.ok) throw new TypeError(answer?.error ?? "That did not work.");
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
    const answer = await call(`/state/${skin}/${turn}`);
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
      stopped("This page has expired. Click the ClawdStage icon by the clock and choose Settings.");
    } else if (error instanceof TypeError && !state) {
      stopped(`ClawdStage does not answer. Start it, then choose Settings from its icon by the clock.`);
    } else {
      stopped("ClawdStage has stopped. Start it, then choose Settings from its icon by the clock.");
    }
  } finally {
    waiting -= 1;
  }
}

async function change(what) {
  saving += 1;
  let done = false;
  try {
    await call("/change", { method: "POST", body: JSON.stringify(what) });
    $("toast").hidden = true;
    done = true;
  } catch (error) {
    text($("toast"), error.message === "locked" ? "This page has expired." : `Not saved: ${error.message}`);
    $("toast").hidden = false;
  }
  saving -= 1;
  await refresh();
  return done;
}

/* Drawing. Texts only ever go in as text. */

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
  const card = scene === "live" ? state.live : state.example;
  $("stage").classList.toggle("empty", !card);
  if (card) drawCard(card);
  text($("status"), status());
  text($("pause"), state.paused ? "Resume" : "Pause");
  $("another").hidden = scene === "live";
  document.querySelector(`[name="scene"][value="${scene}"]`).checked = true;

  $("problems").hidden = state.problems.length === 0;
  text(
    $("problems"),
    `Claude Code will not talk to ClawdStage yet. In its settings, ${state.problems.join(" and ")}.`,
  );

  for (const input of document.querySelectorAll("[data-setting]")) {
    const value = settings[input.dataset.setting];
    if (input.type === "checkbox") {
      input.checked = value;
    } else {
      if (![...input.options].some((option) => option.value === String(value))) {
        input.add(new Option(`${value} seconds`, value));
      }
      input.value = value;
    }
  }
  $("autostart").checked = state.autostart;

  list("entries", settings.stealth, (entry) =>
    item(entry, "", "Show again", { unhide: entry }));
  const open = state.projects.filter((project) => !project.hidden);
  $("seen").hidden = open.length === 0;
  list("projects", open, ({ name, path }) => item(name, path, "Hide", { hide: path }));
}

function item(name, path, action, what) {
  const label = make("span", {}, make("b", { textContent: name }));
  if (path) label.append(make("small", { textContent: path }));
  const button = make("button", { type: "button", textContent: action, onclick: () => change(what) });
  button.ariaLabel = `${action}: ${path || name}`;
  return make("li", {}, label, button);
}

function status() {
  if (scene !== "live") return "An example with a made-up project";
  if (!state.live && state.delivery === "onItsWay") return "The card is being taken down.";
  if (state.paused) return "Paused. Discord shows nothing.";
  if (!state.live) return "Claude Code is not at work, or only in hidden projects.";
  return {
    offline: "Discord does not answer. The card appears once Discord is open.",
    onItsWay: "On its way to Discord. This can take up to 20 seconds.",
    done: "This is on your Discord profile now.",
    refused: "Discord did not accept this card. The next one will be tried.",
  }[state.delivery];
}

function drawCard(card) {
  text($("kind"), card.type === 3 ? "Watching" : "Playing");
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

for (const [value, name] of Object.entries(SCENES)) {
  const input = make("input", { type: "radio", name: "scene", value });
  input.addEventListener("change", () => {
    scene = value;
    refresh();
  });
  $("scenes").append(make("label", {}, input, make("span", { textContent: name })));
}
for (const [value, name] of Object.entries(STAYS)) {
  document.querySelector("[data-number]").add(new Option(name, value));
}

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

for (const row of document.querySelectorAll("[data-look].row")) {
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
$("add").addEventListener("submit", async (event) => {
  event.preventDefault();
  if (await change({ hide: $("entry").value })) $("entry").value = "";
});

document.addEventListener("visibilitychange", () => document.hidden || refresh());
// One question at a time: a stopped program takes the browser seconds to notice.
setInterval(() => document.hidden || saving || waiting || refresh(), 1000);
setInterval(tick, 500);
refresh();
