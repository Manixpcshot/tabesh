// The Alt+W cheat menu over the game. Rust shows and hides the window; this
// draws whatever game it was opened for.
const { invoke } = window.__TAURI__.core;

const panel = document.querySelector(".panel");
const COLORS = { "gta-v": "#ff7a3d", rdr2: "#e5484d", brotato: "#f0b64a", muck: "#50c8be" };

let language = "en";
let current = null;
let drawn = "";
/** The section shown, by game. */
const picked = new Map();
/** The player's own picture of the open game, read once each time it opens. */
let custom = null;
let toastTimer;

function t(key, values = {}) {
  const text = STRINGS[language][key] ?? STRINGS.en[key] ?? key;
  return text.replace(/\{(\w+)\}/g, (_, name) => values[name] ?? "");
}

function toast(message) {
  const element = document.getElementById("toast");
  element.textContent = message;
  element.classList.add("visible");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => element.classList.remove("visible"), 4000);
}

async function run(command, args) {
  try {
    await invoke(command, args);
  } catch (error) {
    const [code, ...detail] = String(error).split(":");
    const known = STRINGS.en[`error.${code}`];
    toast(known ? t(`error.${code}`, { detail: detail.join(":") }) : String(error));
    // Typing a code closes the menu first; come back to say what went wrong.
    if (command === "cheats_type") await invoke("menu_open", { id: args.id });
  }
  drawn = "";
  await load();
}

const close = () => invoke("menu_close");

async function load() {
  const open = await invoke("menu_state");
  if (!open) {
    current = null;
    custom = null;
    panel.hidden = true;
    return;
  }
  const { id } = open;
  const [view, snapshot] = await Promise.all([invoke("cheats_view", { id }), invoke("snapshot")]);
  const game = snapshot.games.find((g) => g.id === id);
  language = snapshot.preferences.language === "fa" ? "fa" : "en";
  // Up to 12 MB of picture, so not fetched again at every poll.
  // A game found in a store has a picture there, not among Tabesh's own.
  const own = game.page.art || game.picture;
  if (own && custom?.id !== id) custom = { id, url: await invoke("art_url", { id }) };
  const art = (own && custom?.url) || `assets/${id}.jpg`;
  current = { id, view, game, art };
  render();
}

function render() {
  const { id, view, game, art } = current;
  const section = picked.get(id);
  const key = JSON.stringify([id, view, language, section, game.page]);
  panel.hidden = false;
  // Redrawn only on a change, so presses are not lost.
  if (key === drawn) return;
  drawn = key;

  document.documentElement.lang = language;
  document.documentElement.dir = language === "fa" ? "rtl" : "ltr";
  panel.style.setProperty("--accent", game.page.accent ?? COLORS[id] ?? "#7c8cff");
  panel.style.setProperty("--art", `url("${art}")`);
  panel.setAttribute("aria-label", t("cheats.menu"));

  const on = view.install === "installed";
  const status = on ? cheatStatus(id, view) : null;
  panel.querySelector("header").replaceChildren(
    h("div", { className: "picture" }),
    h(
      "div",
      { className: "title" },
      h("small", {}, "★ TABESH CHEATS"),
      h("h1", { dir: "auto" }, game.page.name ?? game.title),
      h(
        "p",
        { className: status?.split(".")[0] ?? "" },
        status ? t(`cheats.${status}`) : t(cheatHint(view)),
      ),
    ),
    named(
      switchControl("", on, (value) => run("cheats_enable", { id, on: value })),
      t("cheats.master"),
    ),
    h(
      "button",
      { type: "button", className: "close", "aria-label": t("window.close"), onclick: close },
      "✕",
    ),
  );

  const sections = on
    ? cheatSections(id, view, {
        t,
        set: (key, value) => run("cheats_set", { id, key, value: Number(value) }),
        act: (action, value) => run("cheats_action", { id, action, value }),
        type: (code) => run("cheats_type", { id, code }),
      })
    : [];
  const active = sections.find((s) => s.id === section) ?? sections[0];
  panel.querySelector("nav").replaceChildren(
    ...sections.map((s) =>
      h(
        "button",
        {
          type: "button",
          "aria-pressed": String(s === active),
          onclick: () => {
            picked.set(id, s.id);
            render();
          },
        },
        h("span", { "aria-hidden": "true" }, s.icon),
        t(`cheats.group.${s.id}`),
      ),
    ),
  );
  panel.querySelector(".body").hidden = !on;
  const main = panel.querySelector("main");
  const scroll = main.scrollTop;
  main.replaceChildren(...(active?.nodes.flat(Infinity) ?? []));
  main.scrollTop = scroll;
  panel.querySelector("footer").replaceChildren(
    h("span", {}, t(on ? `cheats.warning.${view.kind}` : "cheats.menuHint")),
    h("kbd", { dir: "ltr" }, "Alt + W"),
  );
}

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") close();
});
document.addEventListener("contextmenu", (event) => event.preventDefault());

async function poll() {
  try {
    await load();
  } finally {
    setTimeout(poll, current ? 700 : 200);
  }
}
poll();
