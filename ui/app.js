// The launcher UI. Game facts and settings come from Rust; this file draws them.
const { invoke } = window.__TAURI__.core;
const appWindow = window.__TAURI__.window.getCurrentWindow();

/** The settings sections, each with the path of its icon on a 24px grid. */
const SECTIONS = {
  general: "M4 7h10M18 7h2M4 17h4M12 17h8M14 4v6M8 14v6",
  ingame: "M7 8h10a4 4 0 0 1 4 4v3a2.5 2.5 0 0 1-4.5 1.5L15 15H9l-1.5 1.5A2.5 2.5 0 0 1 3 15v-3a4 4 0 0 1 4-4ZM8 10v4M6 12h4M16 12h.01",
  appearance: "M12 3a9 9 0 1 0 0 18c1.5 0 2-1 1.5-2s0-2 1.500-2H17a4 4 0 0 0 4-4c0-5.500-4-10-9-10ZM7.5 12h.01M10 7.5h.01M15 8h.01",
  games: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z",
  backup: "M12 3v11M8 10l4 4 4-4M4 17v3h16v-3",
  about: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM12 11v5M12 8h.01",
};
const TABS = ["overview", "overlay", "cheats", "customize"];
/** The blocks of a game's overview; `PageSettings::BLOCKS` in settings.rs. */
const BLOCKS = ["overlay", "system", "tools", "location"];
/** Window, panel and line colours, and the accent that suits them. */
const THEMES = {
  night: ["#07080d", "#10121c", "#23273a", "#7c8cff"],
  black: ["#000000", "#0b0b0e", "#222228", "#3cc8e0"],
  navy: ["#07101f", "#0e1a30", "#213355", "#4da3ff"],
  plum: ["#120a18", "#1d1127", "#3a2449", "#c77dff"],
  forest: ["#06100b", "#0e1c15", "#1f3a2b", "#54d66e"],
  ember: ["#130906", "#21100b", "#432317", "#ff7a3d"],
  rose: ["#150a10", "#241019", "#47202f", "#ff6b9d"],
  daylight: ["#eef0f6", "#ffffff", "#d4d8e6", "#4f5fe0"],
};
const BACKDROPS = ["glow", "aurora", "grid", "none"];
const ANCHORS = [
  "top-left",
  "top-center",
  "top-right",
  "bottom-left",
  "bottom-center",
  "bottom-right",
];
const HOTKEYS = {
  off: null,
  "ctrl-shift-o": "Ctrl + Shift + O",
  "ctrl-alt-o": "Ctrl + Alt + O",
  "ctrl-shift-f10": "Ctrl + Shift + F10",
};
const ACCENTS = ["#7c8cff", "#ff7a3d", "#54d66e", "#f0b64a", "#e95ca8", "#3cc8e0"];
/** Each game's own colour; also used by the native overlay. */
const GAME_COLORS = {
  "gta-v": "#ff7a3d",
  rdr2: "#e5484d",
  "minecraft-java": "#54d66e",
  brotato: "#f0b64a",
  muck: "#50c8be",
  "among-us": "#ff5c6c",
  inzoi: "#a88bff",
  cs2: "#e8c44a",
  dinkum: "#ec8648",
};

const state = {
  snapshot: null,
  page: "library",
  section: "general",
  /** The game whose page is open, and the tab on it. */
  game: "gta-v",
  tab: "overview",
  /** The user's own pictures, as `data:` URLs, by game id. */
  art: new Map(),
  /** Bumped on every change, so a snapshot requested earlier is not applied. */
  revision: 0,
  /** A slider value that is being dragged and not saved yet. */
  draft: null,
  /** Games whose launcher was just asked to start them. */
  launching: new Set(),
  /** The newer release, if one was found. */
  update: null,
  updating: false,
  /** The notes of this version, for the About page. */
  notes: "",
};
const cards = new Map();
let toastTimer;

// ---------- helpers ----------

function t(key, values = {}) {
  const language = state.snapshot?.preferences.language === "fa" ? "fa" : "en";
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

function explain(error, game) {
  const [code, ...detail] = String(error).split(":");
  const values = { detail: detail.join(":"), files: game?.executables.join(", ") };
  return STRINGS.en[`error.${code}`] ? t(`error.${code}`, values) : String(error);
}

async function call(command, args, game) {
  try {
    return await invoke(command, args);
  } catch (error) {
    toast(explain(error, game));
    throw error;
  }
}

/** Whether text on this `#rrggbb` colour should be dark. */
function isLight(color) {
  const [r, g, b] = [1, 3, 5].map((at) => parseInt(color.slice(at, at + 2), 16));
  return 0.299 * r + 0.587 * g + 0.114 * b > 140;
}

function themeColors(preferences) {
  if (preferences.theme !== "custom") return THEMES[preferences.theme] ?? THEMES.night;
  const { custom_background: background, custom_panel: panel } = preferences;
  const line = `color-mix(in srgb, ${panel}, ${isLight(panel) ? "#000" : "#fff"} 12%)`;
  return [background, panel, line, preferences.accent];
}

const iconOf = (preferences) =>
  themeIcon(preferences.theme, preferences.custom_background, preferences.accent);

let shownIcon = "";

/** Puts the theme's icon on the window, its taskbar button and the logo. */
async function applyIcon(preferences) {
  const source = iconOf(preferences);
  if (source === shownIcon) return;
  shownIcon = source;
  for (const image of document.querySelectorAll("img.app-icon")) image.src = source;
  const drawing = new Image();
  drawing.src = source;
  await drawing.decode();
  const png = (size) => {
    const canvas = h("canvas", { width: size, height: size });
    const context = canvas.getContext("2d");
    context.imageSmoothingQuality = "high";
    context.drawImage(drawing, 0, 0, size, size);
    return Array.from(atob(canvas.toDataURL("image/png").split(",")[1]), (c) => c.charCodeAt(0));
  };
  // A colour may have changed again while this one was being drawn.
  if (source !== shownIcon) return;
  await invoke("set_app_icon", { small: png(32), big: png(64) }).catch(() => {});
}

/** Colours, background and shapes of the whole window. */
function applyTheme(preferences) {
  const root = document.documentElement;
  const [background, panel, line] = themeColors(preferences);
  root.style.setProperty("--bg", background);
  root.style.setProperty("--panel-solid", panel);
  root.style.setProperty("--line", line);
  root.classList.toggle("light", isLight(background));
  root.classList.toggle("glass", preferences.glass);
  root.dataset.backdrop = preferences.backdrop;
  root.dataset.corners = preferences.corners;
  const picture = preferences.wallpaper && state.art.get("wallpaper");
  root.style.setProperty("--wallpaper", picture ? `url("${picture}")` : "none");
  root.style.setProperty("--wallpaper-dim", picture ? `${preferences.wallpaper_dim}%` : "0%");
  for (const page of document.querySelectorAll(".page")) page.style.zoom = preferences.zoom / 100;
  applyIcon(preferences);
}

const gameById = (id) => state.snapshot.games.find((game) => game.id === id);
const nameOf = (game) => game.page.name ?? game.title;
const colorOf = (game) => game.page.accent ?? GAME_COLORS[game.id] ?? "var(--ui-accent)";
/** The chosen picture, or the one a store keeps, or the built-in one. */
function artOf(game) {
  const own = state.art.get(game.id);
  if (own) return `url("${own}")`;
  if (game.listed) return "linear-gradient(160deg, var(--accent), #12131a 75%)";
  return `url("assets/${game.id}.jpg")`;
}

/** Gives an element the game's colour and picture. */
function dress(element, game) {
  element.style.setProperty("--accent", colorOf(game));
  element.style.setProperty("--art", artOf(game));
}

// Takes the id, not the game: every poll replaces the snapshot, so an object
// kept from an earlier render is out of date.
async function saveOverlay(id, change) {
  state.revision += 1;
  state.draft = null;
  const game = gameById(id);
  Object.assign(game.overlay, change);
  updateGamePage();
  await call("set_overlay", { id: game.id, overlay: game.overlay });
}

async function savePage(id, change) {
  state.revision += 1;
  state.draft = null;
  const game = gameById(id);
  Object.assign(game.page, change);
  renderLibrary();
  updateGamePage();
  await call("set_page", { id, page: game.page });
}

async function savePreferences(change) {
  state.revision += 1;
  state.draft = null;
  Object.assign(state.snapshot.preferences, change);
  applyPreferences();
  renderSystem();
  renderLibrary();
  await call("set_preferences", { preferences: state.snapshot.preferences });
}

async function setFavorite(id, on) {
  state.revision += 1;
  await call("set_favorite", { id, on });
  await reload();
}

async function addGame() {
  const id = await call("add_game").catch(() => null);
  if (!id) return;
  await reload();
  const game = gameById(id);
  if (game) toast(t("game.added", { game: nameOf(game) }));
  if (state.page === "settings") renderSettings();
}

async function removeGame(id) {
  state.revision += 1;
  await call("remove_game", { id });
  await reload();
}

async function locate(game, folder) {
  const added = await call("pick_game_path", { id: game.id, folder }, game);
  if (!added) return;
  toast(t("game.added", { game: nameOf(game) }));
  await reload();
}

/** A launcher can take a while to show the game; do not ask it twice. */
async function launch(id) {
  if (state.launching.has(id)) return;
  const game = gameById(id);
  state.launching.add(id);
  updateGamePage();
  const release = () => {
    state.launching.delete(id);
    updateGamePage();
  };
  try {
    await call("launch_game", { id }, game);
  } catch {
    release();
    return;
  }
  setTimeout(release, 10000);
  toast(t("game.launching", { game: nameOf(game) }));
  if (state.snapshot.preferences.minimize_on_launch) appWindow.minimize();
}

function sourceText(game) {
  if (!game.source) return "";
  return game.source === "manual" ? t("source.manual") : t("source.via", { source: game.source });
}

// ---------- appearance and language ----------

let appliedLanguage;

function applyPreferences() {
  const preferences = state.snapshot.preferences;
  const root = document.documentElement;
  root.style.setProperty("--ui-accent", preferences.accent);
  root.classList.toggle("compact", preferences.card_size === "compact");
  root.classList.toggle("calm", preferences.reduce_motion);
  applyTheme(preferences);
  if (appliedLanguage === preferences.language) return;
  appliedLanguage = preferences.language;
  root.lang = preferences.language;
  root.dir = t("dir");
  for (const element of document.querySelectorAll("[data-i18n]")) {
    element.textContent = t(element.dataset.i18n);
  }
  for (const element of document.querySelectorAll("[data-i18n-label]")) {
    element.setAttribute("aria-label", t(element.dataset.i18nLabel));
    element.title = t(element.dataset.i18nLabel);
  }
  for (const element of document.querySelectorAll("[data-i18n-placeholder]")) {
    element.placeholder = t(element.dataset.i18nPlaceholder);
  }
  for (const card of cards.values()) card.remove();
  cards.clear();
  featuredKey = "";
}

// ---------- library ----------

function createCard(game) {
  const card = h(
    "article",
    { className: "card" },
    h(
      "div",
      { className: "art" },
      h("span", { className: "status" }),
      // Side by side, so one never covers the other.
      h(
        "span",
        { className: "chips" },
        h("span", { className: "pin", hidden: true }, "★"),
        h("span", { className: "cheat-badge", hidden: true }),
        h("span", { className: "hours", dir: "auto" }),
      ),
      h("div", {}, h("h3", { dir: "auto" }), h("p", { className: "source" })),
    ),
    // Covers the card; the texts stay readable one by one to screen readers.
    h("button", { type: "button", className: "open", onclick: () => openGame(game.id) }),
  );
  card.dataset.game = game.id;
  return card;
}

function updateCard(card, game) {
  const status = game.status ?? "scanning";
  card.dataset.status = status;
  dress(card, game);
  card.querySelector(".status").textContent = t(`status.${status}`);
  const pin = card.querySelector(".pin");
  pin.hidden = !game.favorite;
  pin.title = t("library.pinned");
  const badge = card.querySelector(".cheat-badge");
  badge.hidden = !game.cheats;
  badge.textContent = `★ ${t("card.cheats")}`;
  card.querySelector("h3").textContent = nameOf(game);
  card.querySelector(".source").textContent = sourceText(game);
  const hours = card.querySelector(".hours");
  hours.textContent = game.played.seconds >= 60 ? duration(game.played.seconds) : "";
  card.querySelector(".open").setAttribute("aria-label", t("game.open", { game: nameOf(game) }));
}

// ---------- play time ----------

const playPage = document.getElementById("playtime");
/** Days shown in the chart. */
const CHART_DAYS = 14;

function duration(seconds) {
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return t("time.minutes", { m: count(minutes) });
  return t("time.hours", { h: count(Math.floor(minutes / 60)), m: count(minutes % 60) });
}

/** A number in the digits the dates beside it are written in. */
function count(number) {
  const locale = state.snapshot.preferences.language === "fa" ? "fa-IR" : "en-GB";
  return number.toLocaleString(locale, { useGrouping: false });
}

/** The last `count` local dates, oldest first. UTC arithmetic has no DST gaps. */
function lastDays(count) {
  const today = Date.parse(state.snapshot.today);
  return Array.from({ length: count }, (_, i) =>
    new Date(today - (count - 1 - i) * 86400000).toISOString().slice(0, 10),
  );
}

function dayLabel(date, options) {
  const locale = state.snapshot.preferences.language === "fa" ? "fa-IR" : "en-GB";
  return new Intl.DateTimeFormat(locale, { timeZone: "UTC", ...options }).format(Date.parse(date));
}

function lastPlayed(game) {
  const { last } = game.played;
  if (!last) return t("time.never");
  if (last === state.snapshot.today) return t("time.today");
  return dayLabel(last, { day: "numeric", month: "short" });
}

const playedOn = (games, days) =>
  games.reduce((sum, g) => sum + days.reduce((s, d) => s + (g.played.days[d] ?? 0), 0), 0);

let drawnPlaytime;

function renderPlaytime() {
  if (state.page !== "playtime" || !state.snapshot) return;
  const { games, today, preferences } = state.snapshot;
  // Redrawn only when a number on it changes, so focus is kept.
  const key = JSON.stringify([
    today,
    preferences.language,
    games.map((g) => [nameOf(g), colorOf(g), g.page.art, g.played]),
  ]);
  if (key === drawnPlaytime && playPage.firstChild) return;
  drawnPlaytime = key;

  const days = lastDays(CHART_DAYS);
  const totals = days.map((day) => playedOn(games, [day]));
  const peak = Math.max(3600, ...totals);
  const longest = Math.max(1, ...games.map((g) => g.played.seconds));
  const sum = (label, seconds) =>
    h("article", { className: "tile" }, h("h3", {}, t(label)), h("b", {}, duration(seconds)));

  playPage.replaceChildren(
    h(
      "div",
      { className: "tiles" },
      sum("time.total", games.reduce((s, g) => s + g.played.seconds, 0)),
      sum("time.week", playedOn(games, days.slice(-7))),
      sum("time.day", playedOn(games, [today])),
    ),
    h(
      "section",
      { className: "block" },
      h("h3", {}, t("time.chart")),
      h(
        "div",
        { className: "chart", dir: "ltr" },
        days.map((day, i) =>
          h(
            "div",
            { title: `${dayLabel(day, { dateStyle: "medium" })} · ${duration(totals[i])}` },
            h(
              "span",
              {},
              games
                .filter((g) => g.played.days[day])
                .map((g) =>
                  h("i", {
                    style: `height: ${(g.played.days[day] / peak) * 100}%; background: ${colorOf(g)}`,
                  }),
                ),
            ),
            h("small", {}, dayLabel(day, { day: "numeric" })),
          ),
        ),
      ),
    ),
    ...[...games]
      .sort((a, b) => b.played.seconds - a.played.seconds)
      .map((game) => {
        const row = h(
          "button",
          { type: "button", className: "played", onclick: () => openGame(game.id) },
          h("span", { className: "thumb" }),
          h(
            "span",
            { className: "about" },
            h("b", { dir: "auto" }, nameOf(game)),
            h("i", {}, h("s", { style: `width: ${(game.played.seconds / longest) * 100}%` })),
            h(
              "small",
              {},
              t("time.detail", { sessions: count(game.played.sessions), last: lastPlayed(game) }),
            ),
          ),
          h("strong", {}, duration(game.played.seconds)),
        );
        row.dataset.game = game.id;
        dress(row, game);
        return row;
      }),
    h("p", { className: "hint" }, t("time.hint")),
  );
}

async function resetPlaytime(id) {
  await call("reset_playtime", { id });
  await reload();
}

// ---------- this PC ----------

const GIB = 1073741824;
const gb = (bytes) => (bytes / GIB).toFixed(1);
const rate = (bytes) =>
  bytes < 1000 * 1024
    ? `${Math.round(bytes / 1024)} KB/s`
    : `${(bytes / 1048576).toFixed(1)} MB/s`;
const percentage = (load) => (load === null ? "—" : `${Math.round(load * 100)}%`);

/** The system tiles. `history` is the column of `stats.history` to draw. */
const TILES = [
  {
    id: "cpu",
    history: 0,
    value: (s) => percentage(s.cpu),
    detail: (s) => s.cpu_name ?? "",
  },
  {
    id: "gpu",
    history: 1,
    value: (s) => percentage(s.gpu),
    detail: (s) => s.gpu_name ?? "",
  },
  {
    id: "ram",
    history: 2,
    value: (s) => (s.ram_total ? `${gb(s.ram_used)} GB` : "—"),
    detail: (s) =>
      s.ram_total ? t("system.ram", { total: gb(s.ram_total), cache: gb(s.ram_cached) }) : "",
  },
  {
    id: "vram",
    value: (s) => (s.vram_used === null ? "—" : `${gb(s.vram_used)} GB`),
    detail: (s) => (s.vram_total ? t("system.of", { total: gb(s.vram_total) }) : ""),
    level: (s) => (s.vram_total ? s.vram_used / s.vram_total : 0),
  },
  {
    id: "fps",
    history: 3,
    value: (s) => (s.fps === null ? "—" : String(Math.round(s.fps))),
    detail: (s) => {
      if (s.fps !== null) return t("system.low", { low: Math.round(s.fps_low) });
      return s.game ? t("system.noFrames") : t("system.startGame");
    },
  },
  {
    id: "network",
    value: (s) => (s.net_down === null ? "—" : `↓ ${rate(s.net_down)}`),
    detail: (s) => (s.net_up === null ? "" : `↑ ${rate(s.net_up)}`),
  },
];

/** A graph of the last minute. FPS scales to its own maximum, loads to 100%. */
function graph(points, isLoad) {
  const known = points.filter((p) => p !== null);
  const top = isLoad ? 1 : Math.max(60, ...known) * 1.1;
  return points
    .map((p, i) => (p === null ? null : `${60 - points.length + i},${30 - (p / top) * 28}`))
    .filter(Boolean)
    .join(" ");
}

function createTile({ id, history }) {
  const tile = h(
    "article",
    { className: "tile" },
    h("h3", {}),
    h("b", { dir: "ltr" }),
    h("p", { dir: "auto" }),
  );
  tile.dataset.tile = id;
  if (history === undefined) {
    tile.append(h("i", {}, h("s", {})));
  } else {
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("viewBox", "0 0 59 31");
    svg.setAttribute("preserveAspectRatio", "none");
    svg.append(document.createElementNS("http://www.w3.org/2000/svg", "polyline"));
    tile.append(svg);
  }
  return tile;
}

async function allowFps() {
  await call("allow_fps");
  toast(t("fps.requested"));
}

function restartButton() {
  return h("button", { type: "button", onclick: () => call("restart_elevated").catch(() => {}) }, t("general.restart"));
}

function fpsFix() {
  const allow = h("button", { type: "button", onclick: allowFps }, t("fps.allow"));
  return h("div", { className: "actions" }, allow, state.snapshot.elevated ? null : restartButton());
}

let shownBanner;

/** Says at the top of the library why there will be no frame rate. */
function renderFpsBanner() {
  const { stats, preferences } = state.snapshot;
  const banner = document.querySelector(".fps-banner");
  const list = notices(stats, preferences).filter(([text]) => text.startsWith("fps."));
  const key = [preferences.language, ...list.map(([text]) => text)].join();
  if (key === shownBanner) return;
  shownBanner = key;
  banner.hidden = !list.length;
  banner.replaceChildren(...list.map(([text, action]) => h("div", {}, h("p", {}, t(text)), action)));
}

/** Things that keep a part of the overlay from working, and what to do. */
function notices(stats, preferences) {
  const list = [];
  if (!stats.fps_allowed && !stats.rtss) {
    list.push(["fps.blocked", fpsFix()]);
  } else if (["failed", "silent", "none"].includes(stats.fps_status)) {
    list.push([`fps.${stats.fps_status}`, stats.fps_status === "none" || state.snapshot.elevated ? null : restartButton()]);
  }
  if (!stats.rtss && (stats.exclusive || preferences.renderer === "rtss")) {
    list.push([stats.exclusive ? "system.exclusive" : "system.noRtss", null]);
  }
  return list;
}

function updateTiles(container, stats) {
  for (const spec of TILES) {
    const tile = container.querySelector(`[data-tile="${spec.id}"]`);
    tile.querySelector("h3").textContent = t(`system.tile.${spec.id}`);
    tile.querySelector("b").textContent = spec.value(stats);
    const detail = tile.querySelector("p");
    detail.textContent = spec.detail(stats);
    detail.title = detail.textContent;
    if (spec.history === undefined) {
      const level = spec.level?.(stats);
      tile.querySelector("i").hidden = level === undefined;
      tile.querySelector("s").style.width = `${Math.min(level ?? 0, 1) * 100}%`;
    } else {
      const points = stats.history.map((sample) => sample[spec.history]);
      tile.querySelector("polyline").setAttribute("points", graph(points, spec.id !== "fps"));
    }
  }
}

let shownNotices;

function renderSystem() {
  renderFpsBanner();
  const { stats, preferences } = state.snapshot;
  const section = document.getElementById("system");
  section.hidden = !preferences.show_dashboard;
  if (section.hidden) return;
  if (section.dataset.language !== preferences.language) {
    section.dataset.language = preferences.language;
    shownNotices = undefined;
    section.replaceChildren(
      h("h2", {}, t("system.title")),
      h("div", { className: "tiles" }, TILES.map(createTile)),
      h("div", { className: "notices" }),
      h("p", { className: "hint tip" }),
    );
  }

  updateTiles(section, stats);
  // Rebuilt only on change, so the button keeps keyboard focus.
  const list = notices(stats, preferences);
  const key = list.map(([text]) => text).join();
  if (key !== shownNotices) {
    shownNotices = key;
    section
      .querySelector(".notices")
      .replaceChildren(...list.map(([text, action]) => h("div", {}, h("p", {}, t(text)), action)));
  }
  const hotkey = HOTKEYS[preferences.hotkey];
  section.querySelector(".tip").textContent = hotkey ? t("system.tip", { hotkey }) : "";
}

const LIBRARY_SORTS = ["default", "name", "played", "recent"];

/** Running games lead, then pinned ones, then the chosen order. */
function libraryOrder(sort) {
  const rank = { running: 0, ready: 1, not_installed: 2 };
  const by = {
    default: () => 0,
    name: (a, b) => nameOf(a).localeCompare(nameOf(b)),
    played: (a, b) => b.played.seconds - a.played.seconds,
    recent: (a, b) => (b.played.last ?? "").localeCompare(a.played.last ?? ""),
  }[sort] ?? (() => 0);
  return (a, b) =>
    (b.status === "running") - (a.status === "running") ||
    b.favorite - a.favorite ||
    by(a, b) ||
    rank[a.status] - rank[b.status];
}

const LIBRARY_FILTERS = ["all", "favorites", "ready", "running", "cheats", "missing"];

/** Whether a game passes the chosen library filter chip. */
function filterMatches(game, filter) {
  switch (filter) {
    case "favorites":
      return game.favorite;
    case "ready":
      return game.status !== "not_installed";
    case "running":
      return game.status === "running";
    case "cheats":
      return game.cheats;
    case "missing":
      return game.status === "not_installed";
    default:
      return true;
  }
}

/** The filter chips; rebuilt only when the language changes. */
let filtersLanguage;
function buildLibFilters() {
  const language = state.snapshot.preferences.language;
  if (filtersLanguage === language) return;
  filtersLanguage = language;
  document.getElementById("libfilters").replaceChildren(
    ...LIBRARY_FILTERS.map((filter) =>
      h(
        "button",
        {
          type: "button",
          "data-filter": filter,
          onclick: () => savePreferences({ library_filter: filter }),
        },
        t(`library.filter.${filter}`),
      ),
    ),
  );
}

let featuredKey = "";

/** The wide “continue playing” banner over the shelves. */
function renderFeatured(candidate) {
  const slot = document.getElementById("featured");
  const key = candidate ? `${candidate.id}|${candidate.status}|${candidate.cheats}` : "";
  if (key === featuredKey) return;
  featuredKey = key;
  slot.hidden = !candidate;
  if (!candidate) return;
  const banner = h(
    "article",
    { className: "featured", onclick: () => openGame(candidate.id) },
    h("div", { className: "f-art" }),
    h(
      "div",
      { className: "f-body" },
      h("span", { className: "f-kicker" }, t("library.featured")),
      h("h3", { dir: "auto" }, nameOf(candidate)),
      h(
        "p",
        { className: "f-meta" },
        [sourceText(candidate), lastPlayed(candidate)].filter(Boolean).join(" · "),
      ),
      h(
        "div",
        { className: "f-actions" },
        h(
          "button",
          {
            type: "button",
            className: "primary",
            disabled: candidate.status !== "ready",
            onclick: (event) => {
              event.stopPropagation();
              launch(candidate.id);
            },
          },
          candidate.status === "running" ? t("game.running") : `▶ ${t("game.play")}`,
        ),
        candidate.cheats
          ? h(
              "button",
              {
                type: "button",
                onclick: (event) => {
                  event.stopPropagation();
                  openGame(candidate.id, "cheats");
                },
              },
              `★ ${t("card.cheats")}`,
            )
          : null,
      ),
    ),
  );
  dress(banner, candidate);
  slot.replaceChildren(banner);
}

/** What the wide banner offers: what is running, else the last thing played. */
function featuredCandidate(shown) {
  const pool = shown.filter((game) => game.status !== "not_installed");
  return (
    pool.find((game) => game.status === "running") ??
    pool
      .filter((game) => game.played.last)
      .sort(
        (a, b) =>
          (b.played.last ?? "").localeCompare(a.played.last ?? "") ||
          b.played.seconds - a.played.seconds,
      )[0] ??
    [...pool].sort((a, b) => b.played.seconds - a.played.seconds)[0] ??
    null
  );
}

/** Steam-style shelves: playing, pinned and recently played get their own. */
function renderLibrary() {
  const { games } = state.snapshot;
  if (games.some((game) => game.status === null)) return;
  document.querySelector(".loading").hidden = true;
  const preferences = state.snapshot.preferences;
  const sorted = [...games].sort(libraryOrder(preferences.library_sort));
  document.getElementById("sort").value = preferences.library_sort;
  document.querySelector(".libbar").hidden = false;
  buildLibFilters();
  const filter = LIBRARY_FILTERS.includes(preferences.library_filter)
    ? preferences.library_filter
    : "all";
  for (const button of document.querySelectorAll("#libfilters button")) {
    button.setAttribute("aria-pressed", String(button.dataset.filter === filter));
  }

  // Games can leave the library.
  for (const [id, card] of cards) {
    if (gameById(id)) continue;
    card.remove();
    cards.delete(id);
  }
  const wanted = document.getElementById("search").value.trim().toLocaleLowerCase();
  const matches = (game) =>
    [nameOf(game), game.title, game.source ?? ""].some((name) =>
      name.toLocaleLowerCase().includes(wanted),
    );
  const shown = sorted.filter(matches);
  const shelfMode = filter === "all" && !wanted;
  for (const game of sorted) if (!matches(game)) cards.get(game.id)?.remove();
  document.querySelector(".no-match").hidden = shown.length > 0;

  renderFeatured(shelfMode ? featuredCandidate(shown) : null);

  const groups = { running: [], pinned: [], recent: [], installed: [], missing: [] };
  if (shelfMode) {
    for (const game of shown) {
      if (game.status === "running") groups.running.push(game);
      else if (game.status === "not_installed") groups.missing.push(game);
      else if (game.favorite) groups.pinned.push(game);
      else if (game.played.seconds > 0) groups.recent.push(game);
      else groups.installed.push(game);
    }
    groups.recent.sort(
      (a, b) =>
        (b.played.last ?? "").localeCompare(a.played.last ?? "") ||
        b.played.seconds - a.played.seconds,
    );
  } else {
    for (const game of shown.filter((game) => filterMatches(game, filter))) {
      groups[game.status === "not_installed" ? "missing" : "installed"].push(game);
    }
  }

  // Cards a filter kept out leave whichever shelf they were on.
  const placed = new Set(Object.values(groups).flat().map((game) => game.id));
  for (const [id, card] of cards) if (!placed.has(id)) card.remove();

  for (const [name, members] of Object.entries(groups)) {
    const section = document.querySelector(`[data-group="${name}"]`);
    const grid = section.querySelector(".grid");
    section.hidden = members.length === 0;
    section.querySelector("small").textContent = members.length;
    members.forEach((game, index) => {
      if (!cards.has(game.id)) {
        const card = createCard(game);
        cards.set(game.id, card);
        // A short rise the first time a card appears; the class is taken
        // away afterwards, so polls and filter changes stay still.
        card.style.setProperty("--i", Math.min(index, 12));
        card.classList.add("enter");
        setTimeout(() => card.classList.remove("enter"), 1400);
      }
      const card = cards.get(game.id);
      // Only move cards that are out of place, to keep keyboard focus.
      if (grid.children[index] !== card) grid.insertBefore(card, grid.children[index] ?? null);
      updateCard(card, game);
    });
  }
}

// ---------- settings controls ----------

function select(options, selected, onchange) {
  const element = h(
    "select",
    { onchange: (e) => onchange(e.target.value) },
    options.map(([value, label]) => h("option", { value }, label)),
  );
  element.value = selected;
  return element;
}

function slider(value, { min, max, step, unit }, oninput, onchange) {
  const output = h("output", { dir: "ltr" }, `${value}${unit}`);
  const input = h("input", {
    type: "range",
    min,
    max,
    step,
    value,
    dir: "ltr",
    oninput: (e) => {
      output.textContent = `${e.target.value}${unit}`;
      oninput(Number(e.target.value));
    },
    onchange: (e) => onchange(Number(e.target.value)),
  });
  return h("div", { className: "slider" }, input, output);
}

function swatches(colors, selected, onpick, extra) {
  return h(
    "div",
    { className: "swatches" },
    extra,
    colors.map((color) =>
      h("button", {
        type: "button",
        className: "swatch",
        style: `--swatch: ${color}`,
        "aria-label": color,
        "aria-pressed": String(color === selected),
        onclick: () => onpick(color),
      }),
    ),
    h("input", {
      type: "color",
      value: selected ?? "#ffffff",
      onchange: (e) => onpick(e.target.value),
    }),
  );
}

// ---------- settings pages ----------

/** A titled card of related rows. */
function group(title, ...rows) {
  return h("section", { className: "group" }, title ? h("h4", {}, t(title)) : null, h("div", { className: "sheet" }, rows));
}

/** A row with an on/off switch, named after its label. */
function toggleRow(label, checked, onchange, hint) {
  return row(t(label), named(switchControl("", checked, onchange), t(label)), hint ? t(hint) : null);
}

/** Saves an app-wide choice and redraws the settings. */
async function saveSetting(change) {
  await savePreferences(change);
  renderSettings();
}

function generalSection() {
  const preferences = state.snapshot.preferences;
  const save = saveSetting;
  return [
    group(
      "group.language",
      row(
        t("general.language"),
        segmented(
          [
            ["en", "English"],
            ["fa", "فارسی"],
          ],
          preferences.language,
          (language) => save({ language }),
        ),
      ),
    ),
    group(
      "group.startup",
      toggleRow(
        "general.autostart",
        state.snapshot.autostart,
        async (on) => {
          await call("set_autostart", { on }).catch(() => {});
          await reload();
        },
        "general.autostartHint",
      ),
      state.snapshot.autostart
        ? toggleRow("general.startMinimized", preferences.start_minimized, (on) => save({ start_minimized: on }))
        : null,
      toggleRow(
        "general.admin",
        preferences.run_as_admin,
        (on) => save({ run_as_admin: on }),
        state.snapshot.elevated ? "general.adminOn" : "general.adminHint",
      ),
      state.snapshot.elevated ? null : adminRow(),
      toggleRow(
        "general.tray",
        preferences.close_to_tray,
        (on) => save({ close_to_tray: on }),
        "general.trayHint",
      ),
      row(
        t("general.heat"),
        select(
          [0, 75, 80, 85, 90, 95].map((v) => [String(v), v ? `${v}°C` : t("hotkey.off")]),
          String(preferences.temp_alert),
          (v) => save({ temp_alert: Number(v) }),
        ),
        t("general.heatHint"),
      ),
      toggleRow("about.autoCheck", preferences.check_updates, (on) => save({ check_updates: on }), "about.autoCheckHint"),
    ),
    group(
      "group.playing",
      toggleRow("general.minimize", preferences.minimize_on_launch, (on) => save({ minimize_on_launch: on }), "general.minimizeHint"),
      preferences.minimize_on_launch
        ? toggleRow("general.restore", preferences.restore_after_game, (on) => save({ restore_after_game: on }), "general.restoreHint")
        : null,
    ),
    group(
      "group.library",
      row(
        t("library.sort"),
        select(
          LIBRARY_SORTS.map((value) => [value, t(`sort.${value}`)]),
          preferences.library_sort,
          (library_sort) => save({ library_sort }),
        ),
        t("general.sortHint"),
      ),
    ),
  ];
}

function ingameSection() {
  const preferences = state.snapshot.preferences;
  const save = saveSetting;
  return [
    group(
      "group.overlay",
      row(
        t("general.hotkey"),
        select(
          Object.entries(HOTKEYS).map(([value, label]) => [value, label ?? t("hotkey.off")]),
          preferences.hotkey,
          (hotkey) => save({ hotkey }),
        ),
        t("general.hotkeyHint"),
      ),
      row(
        t("general.renderer"),
        segmented(
          ["auto", "window", "rtss"].map((value) => [value, t(`renderer.${value}`)]),
          preferences.renderer,
          (renderer) => save({ renderer }),
        ),
        t(state.snapshot.stats.rtss ? "general.rtssFound" : "general.rtssMissing"),
      ),
      row(
        t("general.refresh"),
        select(
          [250, 500, 1000, 2000].map((ms) => [String(ms), t("refresh.ms", { value: ms / 1000 })]),
          String(preferences.refresh_ms),
          (ms) => save({ refresh_ms: Number(ms) }),
        ),
      ),
    ),
    group(
      "group.display",
      toggleRow("general.borderless", preferences.auto_borderless, (on) => save({ auto_borderless: on }), "general.borderlessHint"),
      toggleRow("general.autoRtss", preferences.auto_rtss, (on) => save({ auto_rtss: on }), "general.autoRtssHint"),
      row(
        t("general.fps"),
        state.snapshot.stats.fps_allowed
          ? h("span", { className: "ok" }, t("general.fpsReady"))
          : h("button", { type: "button", onclick: allowFps }, t("fps.allow")),
        t("general.fpsHint"),
      ),
    ),
  ];
}

function themeCard(name, [background, panel, line, accent], preferences, onpick) {
  return h(
    "button",
    {
      type: "button",
      className: "theme",
      "aria-pressed": String(preferences.theme === name),
      style: `--t-bg: ${background}; --t-panel: ${panel}; --t-line: ${line}; --t-accent: ${accent}`,
      onclick: onpick,
    },
    h(
      "span",
      { className: "sample" },
      h("i", {}),
      h("i", {}),
      h("i", {}),
      h("img", { src: themeIcon(name, background, accent), alt: "" }),
    ),
    h("span", {}, t(`theme.${name}`)),
  );
}

function appearanceSection() {
  const preferences = state.snapshot.preferences;
  const save = async (change) => {
    await savePreferences(change);
    renderSettings();
  };
  // Colour wells and sliders redraw only the window while they are being used.
  const live = (change) => {
    Object.assign(preferences, change);
    // Polls must not undo a choice that is not saved yet.
    state.draft = { part: "preferences", change };
    applyTheme(preferences);
  };
  const colorRow = (key) =>
    row(
      t(`appearance.${key}`),
      h("input", {
        type: "color",
        value: preferences[key],
        "aria-label": t(`appearance.${key}`),
        oninput: (e) => live({ [key]: e.target.value }),
        onchange: (e) => save({ [key]: e.target.value }),
      }),
    );
  const wallpaper = async (command) => {
    if ((await call(command, { id: "wallpaper" })) === false) return;
    state.art.delete("wallpaper");
    await reload();
  };
  const custom = [
    preferences.custom_background,
    preferences.custom_panel,
    preferences.custom_panel,
    preferences.accent,
  ];

  return [
    group(
      "appearance.theme",
      h(
        "div",
        { className: "themes" },
        Object.entries(THEMES).map(([name, colors]) =>
          themeCard(name, colors, preferences, () => save({ theme: name, accent: colors[3] })),
        ),
        themeCard("custom", custom, preferences, () => save({ theme: "custom" })),
      ),
      preferences.theme === "custom"
        ? [colorRow("custom_background"), colorRow("custom_panel")]
        : null,
      row(
        t("appearance.accent"),
        swatches(ACCENTS, preferences.accent, (accent) => save({ accent })),
      ),
    ),
    group(
      "group.background",
      row(
        t("appearance.backdrop"),
        segmented(
          BACKDROPS.map((value) => [value, t(`backdrop.${value}`)]),
          preferences.backdrop,
          (backdrop) => save({ backdrop }),
        ),
      ),
      row(
        t("appearance.wallpaper"),
        h(
          "div",
          { className: "buttons" },
          h("button", { type: "button", onclick: () => wallpaper("pick_art") }, t("page.choose")),
          preferences.wallpaper
            ? h(
                "button",
                { type: "button", onclick: () => wallpaper("clear_art") },
                t("appearance.noWallpaper"),
              )
            : null,
        ),
        t("page.pictureHint"),
      ),
      preferences.wallpaper
        ? row(
            t("appearance.wallpaperDim"),
            slider(
              preferences.wallpaper_dim,
              { min: 0, max: 95, step: 5, unit: "%" },
              (wallpaper_dim) => live({ wallpaper_dim }),
              (wallpaper_dim) => save({ wallpaper_dim }),
            ),
          )
        : null,
      toggleRow("appearance.glass", preferences.glass, (glass) => save({ glass }), "appearance.glassHint"),
    ),
    group(
      "group.layout",
      row(
        t("appearance.corners"),
        segmented(
          ["sharp", "soft", "round"].map((value) => [value, t(`corners.${value}`)]),
          preferences.corners,
          (corners) => save({ corners }),
        ),
      ),
      row(
        t("appearance.zoom"),
        select(
          [90, 100, 110, 125].map((value) => [String(value), `${value}%`]),
          String(preferences.zoom),
          (zoom) => save({ zoom: Number(zoom) }),
        ),
      ),
      row(
        t("appearance.cards"),
        segmented(
          [
            ["compact", t("appearance.compact")],
            ["large", t("appearance.large")],
          ],
          preferences.card_size,
          (card_size) => save({ card_size }),
        ),
      ),
      toggleRow("appearance.motion", preferences.reduce_motion, (on) => save({ reduce_motion: on }), "appearance.motionHint"),
      toggleRow("appearance.dashboard", preferences.show_dashboard, (on) => save({ show_dashboard: on }), "appearance.dashboardHint"),
    ),
  ];
}

function overlaySection() {
  const game = gameById(state.game);
  const overlay = game.overlay;
  const save = async (change) => {
    await saveOverlay(game.id, change);
    renderGame();
  };
  // Sliders redraw only the preview while dragging, so they keep the pointer.
  const range = (key, limits) =>
    slider(
      overlay[key],
      limits,
      (value) => {
        state.draft = { id: game.id, part: "overlay", change: { [key]: value } };
        gameById(game.id).overlay[key] = value;
        drawPreview();
      },
      (value) => saveOverlay(game.id, { [key]: value }),
    );

  const color = (key, colors) =>
    row(
      t(`overlay.${key}`),
      swatches(colors, overlay[key], (value) => save({ [key]: value })),
    );
  const toggle = (label, key) =>
    row(
      t(label),
      switchControl("", overlay[key], (on) => save({ [key]: on })),
    );

  const controls = h(
    "div",
    { className: "controls" },
    row(
      t("overlay.enabled"),
      switchControl("", overlay.enabled, (enabled) => save({ enabled })),
    ),
    state.snapshot.stats.fps_allowed || state.snapshot.stats.rtss
      ? null
      : row(
          t("general.fps"),
          h("button", { type: "button", onclick: allowFps }, t("fps.allow")),
          t("fps.blocked"),
        ),
    row(
      t("fill.title"),
      named(
        switchControl("", game.fill_screen, (on) => setFillScreen(game.id, on)),
        t("fill.title"),
      ),
      t(game.edits_settings ? "fill.hint" : "fill.hintWindow"),
    ),
    // Nothing is offered that would load into a game guarded by anti-cheat.
    game.anti_cheat
      ? row(
          t("rtss.title"),
          h("span", { className: "hint" }, "—"),
          t(game.listed ? "rtss.unknown" : "rtss.protected"),
        )
      : row(t("rtss.title"), rtssControl(), t("rtss.hint")),
    row(
      t("overlay.preset"),
      h(
        "div",
        { className: "buttons" },
        Object.entries(PRESETS).map(([name, preset]) =>
          h("button", { type: "button", onclick: () => save(preset) }, t(`preset.${name}`)),
        ),
      ),
    ),
    row(
      t("overlay.layout"),
      segmented(
        ["panel", "bar"].map((value) => [value, t(`layout.${value}`)]),
        overlay.layout,
        (layout) => save({ layout }),
      ),
    ),
    row(
      t("overlay.position"),
      h(
        "div",
        { className: "anchors", dir: "ltr" },
        ANCHORS.map((anchor) =>
          h("button", {
            type: "button",
            "data-anchor": anchor,
            title: t(`anchor.${anchor}`),
            "aria-label": t(`anchor.${anchor}`),
            "aria-pressed": String(!overlay.free && anchor === overlay.corner),
            onclick: () => save({ corner: anchor, free: null }),
          }),
        ),
      ),
    ),
    row(t("overlay.marginX"), range("margin_x", { min: 0, max: 400, step: 4, unit: " px" })),
    row(t("overlay.marginY"), range("margin_y", { min: 0, max: 400, step: 4, unit: " px" })),
    row(t("overlay.scale"), range("scale", { min: 50, max: 300, step: 5, unit: "%" })),
    row(t("overlay.opacity"), range("opacity", { min: 10, max: 100, step: 5, unit: "%" })),
    overlay.layout === "panel"
      ? row(t("overlay.width"), range("width", { min: 180, max: 460, step: 10, unit: " px" }))
      : null,
    row(t("overlay.spacing"), range("spacing", { min: 0, max: 20, step: 1, unit: " px" })),
    row(t("overlay.radius"), range("radius", { min: 0, max: 24, step: 1, unit: " px" })),
    row(
      t("overlay.font"),
      select(
        FONTS.map((font) => [font, font]),
        overlay.font,
        (font) => save({ font }),
      ),
    ),
    color("text_color", TEXT_COLORS),
    color("label_color", LABEL_COLORS),
    row(
      t("overlay.accent"),
      swatches(
        ACCENTS,
        overlay.accent ?? undefined,
        (accent) => save({ accent }),
        h(
          "button",
          {
            type: "button",
            className: "chip",
            "aria-pressed": String(!overlay.accent),
            onclick: () => save({ accent: null }),
          },
          t("overlay.gameColor"),
        ),
      ),
    ),
    toggle("overlay.showBackground", "show_background"),
    overlay.show_background
      ? color("background", ["#0c0e16", "#000000", "#14213d", "#2a1033"])
      : null,
    toggle("overlay.stripe", "show_stripe"),
    toggle("overlay.border", "border"),
    toggle("overlay.title", "show_title"),
    overlay.show_title
      ? row(
          t("overlay.titleText"),
          h("input", {
            type: "text",
            dir: "auto",
            maxLength: 40,
            value: overlay.title ?? "",
            placeholder: "TABESH",
            "aria-label": t("overlay.titleText"),
            onchange: (e) => save({ title: e.target.value.trim() || null }),
          }),
        )
      : null,
    toggle("overlay.bars", "show_bars"),
    h("h4", {}, t("overlay.widgets")),
    h("p", { className: "hint" }, t("overlay.widgetsHint")),
    orderList(
      state.snapshot.widgets,
      overlay.widgets,
      (id) => t(`widget.${id}`),
      (widgets) => save({ widgets }),
    ),
  );

  const preview = h(
    "div",
    { className: "preview" },
    h("h4", {}, t("overlay.live")),
    draggable(
      h(
        "div",
        { className: "screen", dir: "ltr", style: `--art: ${artOf(game)}` },
        h("div", { className: "stage" }, h("div", { className: "hud" })),
      ),
      game.id,
    ),
    h("p", { className: "hint" }, t("overlay.dragHint")),
    h("p", { className: "hint" }, t("overlay.modeHint")),
    h(
      "div",
      { className: "buttons" },
      h(
        "button",
        {
          type: "button",
          className: "primary",
          onclick: () => call("preview_overlay", { id: game.id }),
        },
        t("overlay.desktop"),
      ),
      h(
        "button",
        {
          type: "button",
          onclick: async () => {
            await call("apply_overlay_to_all", { id: game.id });
            toast(t("overlay.applied"));
            await reload();
          },
        },
        t("overlay.applyAll"),
      ),
      h(
        "button",
        {
          type: "button",
          onclick: async () => {
            await call("reset_overlay", { id: game.id });
            await reload();
          },
        },
        t("overlay.reset"),
      ),
    ),
  );

  return h("div", { className: "editor" }, controls, preview);
}

/** Switches to include items, arrows to order them. */
function orderList(all, selected, label, save) {
  const item = (id, index) => {
    const on = index >= 0;
    const arrow = (offset, key, symbol) =>
      h(
        "button",
        {
          type: "button",
          className: "icon",
          "aria-label": t(key),
          disabled: !on || index + offset < 0 || index + offset >= selected.length,
          onclick: () => {
            const next = [...selected];
            [next[index], next[index + offset]] = [next[index + offset], next[index]];
            save(next);
          },
        },
        symbol,
      );
    return h(
      "li",
      {},
      switchControl(label(id), on, (checked) =>
        save(checked ? [...selected, id] : selected.filter((other) => other !== id)),
      ),
      arrow(-1, "overlay.up", "↑"),
      arrow(1, "overlay.down", "↓"),
    );
  };
  return h(
    "ul",
    { className: "widgets" },
    selected.map(item),
    all.filter((id) => !selected.includes(id)).map((id) => item(id, -1)),
  );
}

const FONTS = ["Segoe UI", "Bahnschrift", "Consolas", "Arial", "Tahoma", "Verdana", "Impact"];
const TEXT_COLORS = ["#f0f3fc", "#ffd166", "#7cf29c", "#6ee7ff", "#ff8fab"];
const LABEL_COLORS = ["#969eb4", "#f0f3fc", "#ffb347", "#54d66e", "#4aa8ff"];
/** Whole looks to start from; each one sets every setting it depends on. */
const PRESETS = {
  classic: { layout: "panel", show_background: true, show_stripe: true, show_title: true, show_bars: true, border: false, radius: 8, spacing: 6, opacity: 85, widgets: ["fps", "cpu", "gpu", "ram"] },
  fps: { layout: "bar", show_background: false, show_stripe: false, show_title: false, show_bars: false, border: false, radius: 0, spacing: 6, opacity: 100, widgets: ["fps"] },
  strip: { layout: "bar", show_background: true, show_stripe: true, show_title: false, show_bars: false, border: false, radius: 8, spacing: 4, opacity: 75, widgets: ["fps", "frametime", "cpu", "gpu", "clock"] },
  full: { layout: "panel", show_background: true, show_stripe: false, show_title: true, show_bars: true, border: true, radius: 14, spacing: 4, opacity: 90, widgets: ["fps", "low", "frametime", "cpu", "gpu", "vram", "ram", "session", "clock"] },
};

/** "Full screen with overlay": the game's own settings file is switched. */
async function setFillScreen(id, on) {
  const game = gameById(id);
  const edited = await call("set_fill_screen", { id, on }, game).catch(() => null);
  if (edited !== null && on) toast(t(edited ? "fill.done" : "fill.manual", { game: nameOf(game) }));
  await reload();
  renderGame();
}

/** Installs or starts RivaTuner, which draws inside the game itself. */
function rtssControl() {
  if (state.snapshot.stats.rtss) return h("span", { className: "hint" }, t("rtss.ready"));
  const button = h(
    "button",
    {
      type: "button",
      onclick: async () => {
        button.disabled = true;
        button.textContent = t("rtss.working");
        try {
          await call("setup_rtss");
          toast(t("rtss.done"));
        } catch {
          // Without the package manager, the download page is the way.
          if (!state.snapshot.rtss_installed) await call("open_rtss_page");
        }
        await reload();
        renderGame();
      },
    },
    t(state.snapshot.rtss_installed ? "rtss.start" : "rtss.install"),
  );
  return button;
}

/** Lets the overlay be dragged anywhere on the preview. */
function draggable(screen, id) {
  const spot = (event) => {
    const stage = screen.getBoundingClientRect();
    const hud = screen.querySelector(".hud").getBoundingClientRect();
    const along = (pointer, size, room) =>
      Math.round(Math.min(Math.max((pointer - size / 2) / (room - size || 1), 0), 1) * 1000);
    return [
      along(event.clientX - stage.left, hud.width, stage.width),
      along(event.clientY - stage.top, hud.height, stage.height),
    ];
  };
  let dragging = false;
  const move = (event) => {
    if (!dragging) return;
    const free = spot(event);
    state.draft = { id, part: "overlay", change: { free } };
    gameById(id).overlay.free = free;
    drawPreview();
  };
  screen.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    dragging = true;
    screen.setPointerCapture(event.pointerId);
    move(event);
  });
  screen.addEventListener("pointermove", move);
  screen.addEventListener("pointerup", async () => {
    if (!dragging) return;
    dragging = false;
    await saveOverlay(id, { free: gameById(id).overlay.free });
    renderGame();
  });
  return screen;
}

/** Mirrors the native overlay (src-tauri/src/overlay.rs) on a 1280×720 stage. */
function drawPreview() {
  const screen = document.querySelector(".screen");
  if (!screen || screen.clientWidth === 0) return;
  const game = gameById(state.game);
  const overlay = game.overlay;
  const [hour, minute] = new Date().toTimeString().split(":");
  const bar = overlay.layout === "bar";
  const samples = {
    fps: ["FPS", "144"],
    low: ["1% LOW", "112 FPS"],
    frametime: ["FRAME", "6.9 ms"],
    cpu: ["CPU", "34%", 0.34],
    gpu: ["GPU", "81%", 0.81],
    vram: ["VRAM", "5.2 / 8.0 GB  ·  65%", 0.65],
    ram: ["RAM", "7.4 / 15.9 GB  ·  47%", 0.47],
    cache: ["CACHE", "3.1 GB"],
    game: ["GAME RAM", "4.2 GB"],
    network: ["NET", "↓ 1.2 MB/s  ↑ 90 KB/s"],
    session: ["SESSION", "0:12:45"],
    clock: ["TIME", `${hour}:${minute}`],
  };

  const hud = screen.querySelector(".hud");
  hud.hidden = overlay.widgets.length === 0;
  hud.classList.toggle("bar", bar);
  hud.style.maxWidth = bar ? `${(1280 - overlay.margin_x) / (overlay.scale / 100)}px` : "";
  hud.style.setProperty("--hud", overlay.accent ?? GAME_COLORS[game.id] ?? "#788cff");
  hud.style.background = overlay.show_background ? overlay.background : "transparent";
  hud.style.textShadow = overlay.show_background ? "none" : "1px 1px #000";
  hud.style.fontFamily = `"${overlay.font}", sans-serif`;
  hud.style.borderRadius = `${overlay.radius}px`;
  hud.style.borderInlineStartColor = overlay.show_stripe ? "" : "transparent";
  hud.style.boxShadow = overlay.border ? "inset 0 0 0 2px var(--hud)" : "none";
  hud.style.width = bar ? "" : `${overlay.width}px`;
  hud.style.gap = bar ? `2px ${10 + overlay.spacing}px` : `${overlay.spacing}px`;
  hud.style.setProperty("--hud-text", overlay.text_color);
  hud.style.setProperty("--hud-label", overlay.label_color);
  hud.style.opacity = overlay.opacity / 100;
  hud.replaceChildren(
    ...(overlay.show_title
      ? [h("header", {}, overlay.title ?? (bar ? "TABESH" : `TABESH  ·  ${nameOf(game)}`))]
      : []),
    ...overlay.widgets.map((id) => {
      const [label, value, ratio] = samples[id];
      return h(
        "div",
        { className: "reading" },
        h("p", {}, h("span", {}, label), h("b", {}, value)),
        ratio !== undefined && overlay.show_bars && !bar
          ? h("i", {}, h("s", { style: `width: ${ratio * 100}%` }))
          : null,
      );
    }),
  );

  const [vertical, horizontal] = overlay.corner.split("-");
  const zoom = overlay.scale / 100;
  const width = hud.offsetWidth * zoom;
  const height = hud.offsetHeight * zoom;
  const x = overlay.free
    ? (Math.max(1280 - width, 0) * overlay.free[0]) / 1000
    : {
        left: overlay.margin_x,
        center: (1280 - width) / 2,
        right: 1280 - width - overlay.margin_x,
      }[horizontal];
  const y = overlay.free
    ? (Math.max(720 - height, 0) * overlay.free[1]) / 1000
    : vertical === "top"
      ? overlay.margin_y
      : 720 - height - overlay.margin_y;
  hud.style.transform = `translate(${x}px, ${y}px) scale(${zoom})`;
  screen.querySelector(".stage").style.transform = `scale(${screen.clientWidth / 1280})`;
}

// ---------- a game's page ----------

const gamePage = document.getElementById("game");

function openGame(id, tab = "overview") {
  state.draft = null;
  state.game = id;
  state.tab = tab;
  showPage("game");
  gamePage.scrollTop = 0;
}

function openTab(tab) {
  state.tab = tab;
  renderGame();
}

function block(title, ...children) {
  return h("section", { className: "block" }, h("h3", {}, title), ...children);
}

function locationButtons(game) {
  return h(
    "div",
    { className: "buttons" },
    h("button", { type: "button", onclick: () => locate(gameById(game.id), true) }, t("game.folder")),
    h("button", { type: "button", onclick: () => locate(gameById(game.id), false) }, t("game.file")),
    game.manual_path
      ? h(
          "button",
          {
            type: "button",
            onclick: async () => {
              await call("clear_game_path", { id: game.id });
              await reload();
            },
          },
          t("games.useAuto"),
        )
      : null,
  );
}

const OVERVIEW = {
  overlay: (game) =>
    block(
      t("block.overlay"),
      h(
        "p",
        { className: "hint" },
        game.overlay.widgets.map((id) => t(`widget.${id}`)).join(" · "),
      ),
      h(
        "div",
        { className: "buttons" },
        h(
          "button",
          { type: "button", onclick: () => call("preview_overlay", { id: game.id }) },
          t("overlay.desktop"),
        ),
        h("button", { type: "button", onclick: () => openTab("overlay") }, t("game.customize")),
      ),
    ),
  system: () => block(t("system.title"), h("div", { className: "tiles" }, TILES.map(createTile))),
  tools: (game) => {
    // Multiplayer only, so there is nothing to promise.
    if (game.id === "cs2" || game.listed) return null;
    if (game.cheats) {
      return block(
        t("block.tools"),
        h("button", { type: "button", onclick: () => openTab("cheats") }, `★ ${t("tab.cheats")}`),
        h("p", { className: "hint" }, t("feature.single")),
      );
    }
    return block(
      t("block.tools"),
      h(
        "ul",
        { className: "features" },
        (game.features.length ? game.features.map((f) => f.kind) : ["training", "mods"]).map(
          (kind) => h("li", {}, `${t(`feature.${kind}`)} · ${t("feature.soon")}`),
        ),
      ),
      h("p", { className: "hint" }, t("feature.single")),
    );
  },
  location: (game) =>
    block(
      t("block.location"),
      h("p", { className: "hint" }, sourceText(game) || t("games.none")),
      game.manual_path ? h("code", { dir: "ltr" }, game.manual_path) : null,
      locationButtons(game),
    ),
};

/** What Rust last said about the open game's cheats. */
let cheats = null;

async function loadCheats() {
  const id = state.game;
  const view = await invoke("cheats_view", { id }).catch(() => null);
  return view && { id, ...view };
}

/** Redraws the tab only when something changed, so presses are not lost. */
async function pollCheats() {
  if (state.page === "game" && state.tab === "cheats" && gameById(state.game).cheats) {
    const next = await loadCheats();
    if (JSON.stringify(next) !== JSON.stringify(cheats)) {
      cheats = next;
      renderGame();
    }
  }
  setTimeout(pollCheats, 700);
}

async function changeCheats(command, args) {
  await call(command, args, gameById(args.id)).catch(() => {});
  cheats = await loadCheats();
  renderGame();
}

function cheatPanel(game) {
  if (cheats?.id !== game.id) return h("p", { className: "hint" }, t("status.scanning"));
  const { id } = cheats;
  if (cheats.install === "no_game") return h("p", { className: "hint" }, t("cheats.noGame"));
  const on = cheats.install === "installed";
  const master = row(
    t("cheats.master"),
    named(
      switchControl("", on, (value) => changeCheats("cheats_enable", { id, on: value })),
      t("cheats.master"),
    ),
    t(cheatHint(cheats)),
  );
  if (!on) return h("div", { className: "custom" }, master);

  const sections = cheatSections(id, cheats, {
    t,
    set: (key, value) => changeCheats("cheats_set", { id, key, value: Number(value) }),
    act: (action, value) => changeCheats("cheats_action", { id, action, value }),
    type: (code) => changeCheats("cheats_type", { id, code }),
  });
  const status = cheatStatus(id, cheats);
  return h(
    "div",
    { className: "custom" },
    master,
    h("p", { className: `cheat-status ${status.split(".")[0]}`, role: "status" }, t(`cheats.${status}`)),
    row(
      t("cheats.menu"),
      h("button", { type: "button", onclick: () => call("menu_open", { id }, game) }, t("cheats.menuOpen")),
      t("cheats.menuHint"),
    ),
    sections.map((section) => [h("h4", {}, `${section.icon}  ${t(`cheats.group.${section.id}`)}`), section.nodes]),
    h("p", { className: "hint" }, t(`cheats.warning.${cheats.kind}`)),
  );
}

function cheatsTab() {
  const game = gameById(state.game);
  if (game.cheats) return cheatPanel(game);
  if (game.id === "cs2") {
    return h("div", { className: "soon" }, h("strong", {}, t("cheats.none")));
  }
  return h(
    "div",
    { className: "soon" },
    h("strong", {}, t("cheats.soon")),
    h("p", {}, t("cheats.text")),
    h("p", { className: "hint" }, t("feature.single")),
  );
}

function customizeTab(game) {
  const { page, id } = game;
  const save = async (change) => {
    await savePage(id, change);
    renderGame();
  };
  // Sliders change only the picture while dragging, so they keep the pointer.
  const range = (key, limits) =>
    slider(
      page[key],
      limits,
      (value) => {
        state.draft = { id, part: "page", change: { [key]: value } };
        gameById(id).page[key] = value;
        updateGamePage();
      },
      (value) => savePage(id, { [key]: value }),
    );
  const choice = (key, values) =>
    segmented(
      values.map((value) => [value, t(`${key}.${value}`)]),
      page[key],
      (value) => save({ [key]: value }),
    );
  const art = async (command) => {
    if ((await call(command, { id }, game)) === false) return;
    state.art.delete(id);
    await reload();
  };

  return h(
    "div",
    { className: "custom" },
    row(
      t("page.name"),
      h("input", {
        type: "text",
        dir: "auto",
        maxLength: 60,
        value: page.name ?? "",
        placeholder: game.title,
        onchange: (e) => save({ name: e.target.value.trim() || null }),
      }),
    ),
    row(
      t("overlay.accent"),
      swatches(
        ACCENTS,
        page.accent ?? undefined,
        (accent) => save({ accent }),
        h(
          "button",
          {
            type: "button",
            className: "chip",
            "aria-pressed": String(!page.accent),
            onclick: () => save({ accent: null }),
          },
          t("overlay.gameColor"),
        ),
      ),
    ),
    row(
      t("page.picture"),
      h(
        "div",
        { className: "buttons" },
        h("button", { type: "button", onclick: () => art("pick_art") }, t("page.choose")),
        page.art
          ? h("button", { type: "button", onclick: () => art("clear_art") }, t("page.builtIn"))
          : null,
      ),
      t("page.pictureHint"),
    ),
    row(t("page.banner"), choice("banner", ["small", "medium", "large"])),
    row(t("page.dim"), range("dim", { min: 0, max: 90, step: 5, unit: "%" })),
    row(t("page.blur"), range("blur", { min: 0, max: 20, step: 1, unit: " px" })),
    row(
      t("page.title"),
      switchControl("", page.show_title, (show_title) => save({ show_title })),
    ),
    row(t("page.align"), choice("align", ["start", "center", "end"])),
    h("h4", {}, t("page.blocks")),
    orderList(
      BLOCKS,
      page.blocks,
      (name) => t(`block.${name}`),
      (blocks) => save({ blocks }),
    ),
    h(
      "div",
      { className: "buttons" },
      h("button", { type: "button", onclick: () => art("reset_page") }, t("page.reset")),
    ),
  );
}

function renderGame() {
  if (state.page !== "game" || !state.snapshot) return;
  const game = gameById(state.game);
  const installed = game.status === "ready" || game.status === "running";
  const content = {
    overview: () =>
      game.page.blocks.length
        ? h("div", { className: "blocks" }, game.page.blocks.map((name) => OVERVIEW[name](game)))
        : h("p", { className: "hint" }, t("page.empty")),
    overlay: overlaySection,
    cheats: cheatsTab,
    customize: () => customizeTab(game),
  };

  const scroll = gamePage.scrollTop;
  gamePage.replaceChildren(
    h(
      "header",
      { className: "hero" },
      h("div", { className: "backdrop" }),
      h(
        "button",
        { type: "button", className: "back", dir: "auto", onclick: () => showPage("library") },
        t("game.back"),
      ),
      h("span", { className: "status" }),
      h("div", {}, h("h1", { dir: "auto" }), h("p", { className: "source" })),
    ),
    h(
      "div",
      { className: "launch" },
      installed
        ? [
            h("button", { type: "button", className: "primary play", onclick: () => launch(game.id) }),
            switchControl(t("overlay.enabled"), game.overlay.enabled, (enabled) =>
              saveOverlay(game.id, { enabled }),
            ),
          ]
        : [h("p", { className: "hint" }, t("game.locate")), locationButtons(game)],
      h(
        "button",
        {
          type: "button",
          className: "pin-toggle",
          "aria-pressed": String(game.favorite),
          onclick: () => setFavorite(game.id, !gameById(game.id).favorite),
        },
        `${game.favorite ? "★" : "☆"} ${t("menu.pin")}`,
      ),
      h("p", { className: "playedfor" }),
      game.note ? h("p", { className: "note" }, t(`note.${game.note}`)) : null,
    ),
    h(
      "div",
      { className: "tabs" },
      segmented(
        TABS.map((tab) => [tab, t(`tab.${tab}`)]),
        state.tab,
        openTab,
      ),
    ),
    content[state.tab](),
  );
  updateGamePage();
  gamePage.scrollTop = scroll;
  drawPreview();
}

/** What changes without rebuilding the page: the look, the status, the readings. */
function updateGamePage() {
  if (state.page !== "game" || !gamePage.firstChild) return;
  const game = gameById(state.game);
  const { page } = game;
  const status = game.status ?? "scanning";
  dress(gamePage, game);
  gamePage.dataset.status = status;
  gamePage.dataset.banner = page.banner;
  gamePage.style.setProperty("--dim", page.dim / 100);
  gamePage.style.setProperty("--blur", `${page.blur}px`);
  gamePage.querySelector(".launch").dataset.align = page.align;
  gamePage.querySelector(".status").textContent = t(`status.${status}`);
  const title = gamePage.querySelector("h1");
  title.textContent = nameOf(game);
  title.hidden = !page.show_title;
  gamePage.querySelector(".hero .source").textContent = sourceText(game);
  const play = gamePage.querySelector(".play");
  if (play) {
    play.disabled = status !== "ready" || state.launching.has(game.id);
    play.textContent = status === "running" ? t("game.running") : `▶  ${t("game.play")}`;
  }
  gamePage.querySelector(".playedfor").textContent = t("time.summary", {
    time: duration(game.played.seconds),
    last: lastPlayed(game),
  });
  const toggle = gamePage.querySelector(".launch .switch input");
  if (toggle) toggle.checked = game.overlay.enabled;
  if (gamePage.querySelector(".tiles")) updateTiles(gamePage, state.snapshot.stats);
}

function gamesSection() {
  return [
    h("p", { className: "hint" }, t("games.hint")),
    group(
      "group.gamelist",
      toggleRow(
        "games.all",
        state.snapshot.preferences.all_games,
        async (on) => {
          await saveSetting({ all_games: on });
          // The list itself changes, which only the program can do.
          await call("rescan_games");
          await reload();
        },
        "games.allHint",
      ),
      state.snapshot.hidden
        ? row(
            t("games.hidden", { n: state.snapshot.hidden }),
            h(
              "button",
              {
                type: "button",
                onclick: async () => {
                  await call("show_hidden");
                  await reload();
                  renderSettings();
                },
              },
              t("games.showHidden"),
            ),
          )
        : null,
      row(t("library.add"), h("button", { type: "button", onclick: addGame }, t("library.add")), t("games.addHint")),
    ),
    // The others are found where their store or the user says they are.
    ...state.snapshot.games.filter((game) => !game.listed).map((game) => {
      const found = game.status === "ready" || game.status === "running";
      return h(
        "div",
        { className: "location", "data-status": game.status },
        h(
          "div",
          {},
          h("b", {}, nameOf(game)),
          h("p", {}, found ? sourceText(game) || t("games.auto") : t("games.none")),
          game.manual_path ? h("code", { dir: "ltr" }, game.manual_path) : null,
          game.note ? h("p", { className: "warning" }, t(`note.${game.note}`)) : null,
          h("p", {}, t("games.expected", { files: game.executables.join(", ") })),
        ),
        h(
          "div",
          { className: "buttons" },
          h("button", { type: "button", onclick: () => locate(game, true) }, t("game.folder")),
          h("button", { type: "button", onclick: () => locate(game, false) }, t("game.file")),
          game.manual_path
            ? h(
                "button",
                {
                  type: "button",
                  onclick: async () => {
                    await call("clear_game_path", { id: game.id });
                    await reload();
                  },
                },
                t("games.useAuto"),
              )
            : null,
        ),
      );
    }),
  ];
}

function backupSection() {
  const file = (command, done) => async () => {
    if (!(await call(command).catch(() => false))) return;
    toast(t(done));
    await reload();
  };
  // Resetting cannot be undone, so it takes a second click.
  const reset = h("button", { type: "button", className: "danger" }, t("backup.reset"));
  reset.addEventListener("click", async () => {
    if (!reset.classList.contains("armed")) {
      reset.classList.add("armed");
      reset.textContent = t("menu.confirm");
      return;
    }
    await call("reset_preferences");
    toast(t("backup.wasReset"));
    await reload();
  });
  return [
    group(
      "group.backup",
      row(
        t("backup.export"),
        h("button", { type: "button", onclick: file("export_settings", "backup.exported") }, t("backup.exportButton")),
        t("backup.exportHint"),
      ),
      row(
        t("backup.import"),
        h("button", { type: "button", onclick: file("import_settings", "backup.imported") }, t("backup.importButton")),
        t("backup.importHint"),
      ),
    ),
    group("group.reset", row(t("backup.resetTitle"), reset, t("backup.resetHint"))),
  ];
}

function aboutSection() {
  return [
    h(
      "div",
      { className: "identity" },
      h("img", { className: "app-icon", src: iconOf(state.snapshot.preferences), alt: "" }),
      h(
        "div",
        {},
        h("b", {}, "TABESH"),
        h("p", {}, t("about.version", { version: state.snapshot.version })),
      ),
      h("button", { type: "button", className: "primary", onclick: () => checkForUpdate(true) }, t("update.check")),
    ),
    h("p", { className: "hint" }, t("about.text")),
    releaseNotes(state.notes) ? group("update.notes", [releaseNotes(state.notes)]) : null,
    group(
      "group.keys",
      [
        ["F11", "keys.fullscreen"],
        ["Esc", "keys.back"],
        ["Alt + W", "keys.cheats"],
        [HOTKEYS[state.snapshot.preferences.hotkey], "keys.overlay"],
      ]
        .filter(([key]) => key)
        .map(([key, what]) => row(t(what), h("kbd", { dir: "ltr" }, key))),
    ),
  ];
}

// ---------- updates ----------

const updateDialog = document.getElementById("update");

/** The part of the release notes written in the interface's language. */
function releaseNotes(notes) {
  const heading = state.snapshot.preferences.language === "fa" ? "## تازه‌ها" : "## What's new";
  const lines = String(notes ?? "").split(/\r?\n/);
  const start = lines.findIndex((line) => line.trim() === heading);
  if (start < 0) return null;
  const rest = lines.slice(start + 1);
  const end = rest.findIndex((line) => line.startsWith("## "));
  const items = rest
    .slice(0, end < 0 ? rest.length : end)
    .filter((line) => line.startsWith("- "))
    .map((line) => h("li", {}, line.slice(2)));
  return items.length ? h("ul", { className: "notes" }, items) : null;
}

/** Asks GitHub for a newer release. Stays quiet at startup unless there is one. */
async function checkForUpdate(manual) {
  let update;
  try {
    update = await invoke("check_update");
  } catch (error) {
    if (manual) toast(explain(error));
    return;
  }
  if (!update) {
    if (manual) toast(t("update.latest"));
    return;
  }
  state.update = update;
  renderUpdate();
  if (!updateDialog.open) updateDialog.showModal();
}

function renderUpdate(error) {
  if (!state.update) return;
  const { version, size, notes } = state.update;
  const changes = releaseNotes(notes);
  const parts = [
    h("h3", {}, t("update.title")),
    h(
      "p",
      {},
      t("update.text", {
        version,
        current: state.snapshot.version,
        size: (size / 1048576).toFixed(1),
      }),
    ),
    changes ? h("h4", {}, t("update.notes")) : null,
    changes,
    h("p", { className: "hint" }, t("update.restart")),
    state.updating ? h("progress", { max: 100, value: 0 }) : null,
    error ? h("p", { className: "warning", role: "alert" }, error) : null,
    h(
      "div",
      { className: "buttons" },
      h(
        "button",
        {
          type: "button",
          className: "primary",
          disabled: state.updating,
          onclick: installUpdate,
        },
        t(state.updating ? "update.downloading" : "update.now"),
      ),
      h(
        "button",
        { type: "button", disabled: state.updating, onclick: () => updateDialog.close() },
        t("update.later"),
      ),
      // A way out if updating itself keeps failing.
      error
        ? h("button", { type: "button", onclick: () => call("open_downloads") }, t("update.manual"))
        : null,
    ),
  ];
  // Unlike h(), replaceChildren would print a null as text.
  updateDialog.replaceChildren(...parts.filter(Boolean));
}

/** Only ever runs from the "Update now" button. On success the app restarts. */
async function installUpdate() {
  state.updating = true;
  renderUpdate();
  try {
    await invoke("install_update");
  } catch (error) {
    state.updating = false;
    renderUpdate(explain(error));
  }
}

updateDialog.addEventListener("cancel", (event) => {
  if (state.updating) event.preventDefault();
});
window.__TAURI__.event.listen("update-progress", ({ payload }) => {
  const bar = updateDialog.querySelector("progress");
  if (bar) bar.value = payload;
});

let drawnSection;

function settingsIcon(path) {
  const namespace = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(namespace, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const line = document.createElementNS(namespace, "path");
  line.setAttribute("d", path);
  svg.append(line);
  return svg;
}

function renderSettings() {
  if (state.page !== "settings" || !state.snapshot) return;
  const sections = {
    general: generalSection,
    ingame: ingameSection,
    appearance: appearanceSection,
    games: gamesSection,
    backup: backupSection,
    about: aboutSection,
  };
  const aside = document.querySelector("#settings aside");
  const panel = document.querySelector("#settings .panel");
  // A redraw after a change keeps the place; another section starts at the top.
  const same = drawnSection === state.section;
  drawnSection = state.section;
  const scroll = same ? panel.scrollTop : 0;
  const controls = () => [...document.querySelectorAll("#settings :is(button, input, select)")];
  const focused = same ? controls().indexOf(document.activeElement) : -1;
  aside.replaceChildren(
    ...Object.entries(SECTIONS).map(([section, icon]) =>
      h(
        "button",
        {
          type: "button",
          "aria-pressed": String(section === state.section),
          onclick: () => openSettings(section),
        },
        settingsIcon(icon),
        h("span", {}, t(`settings.${section}`)),
      ),
    ),
  );
  // Unlike h(), replaceChildren would print a null or an array as text.
  const content = sections[state.section]().flat().filter(Boolean);
  panel.replaceChildren(
    h(
      "header",
      { className: "section-head" },
      h("h2", {}, t(`settings.${state.section}`)),
      h("p", {}, t(`settings.about.${state.section}`)),
    ),
    ...content,
  );
  panel.scrollTop = scroll;
  if (focused >= 0) controls()[focused]?.focus({ preventScroll: true });
}

for (const button of document.querySelectorAll("nav button")) button.prepend(glyph(button.dataset.page));

/** For a start that was not asked: at sign-in, or a declined prompt. */
function adminRow() {
  return h(
    "div",
    { className: "admin-row" },
    h("span", { className: "badge" }, glyph("shield")),
    h("p", {}, t("general.adminOff")),
    h("button", { type: "button", className: "primary", onclick: () => call("restart_elevated").catch(() => {}) }, t("general.restart")),
  );
}

function showPage(page) {
  state.page = page;
  for (const element of document.querySelectorAll(".page")) element.hidden = element.id !== page;
  // A game's page belongs to the library.
  const tab = page === "game" ? "library" : page;
  for (const button of document.querySelectorAll("nav button")) {
    button.setAttribute("aria-pressed", String(button.dataset.page === tab));
  }
  renderSettings();
  renderGame();
  renderPlaytime();
  renderGuide();
  renderControl();
  loadRgb();
  renderTools();
  loadTools();
  renderStats();
  loadStats();
  renderPads();
  loadPads();
}

function openSettings(section) {
  state.draft = null;
  state.section = section;
  showPage("settings");
}

// ---------- data ----------

const locations = () =>
  JSON.stringify([
    state.snapshot?.hidden,
    state.snapshot?.games.map((g) => [g.id, g.status, g.source, g.note, g.manual_path]),
  ]);

async function load() {
  const revision = state.revision;
  const snapshot = await invoke("snapshot");
  if (revision !== state.revision) return false;
  state.snapshot = snapshot;
  const { draft } = state;
  if (draft) {
    const target =
      draft.part === "preferences" ? snapshot.preferences : gameById(draft.id)?.[draft.part];
    if (target) Object.assign(target, draft.change);
  }
  applyPreferences();
  if (!snapshot.preferences.wallpaper) state.art.delete("wallpaper");
  else if (!state.art.has("wallpaper")) {
    state.art.set("wallpaper", await invoke("art_url", { id: "wallpaper" }));
    applyTheme(snapshot.preferences);
  }
  for (const game of snapshot.games) {
    if (!game.page.art && !game.picture) state.art.delete(game.id);
    else if (!state.art.has(game.id)) {
      state.art.set(game.id, await invoke("art_url", { id: game.id }));
    }
  }
  const { ram_used, ram_total } = snapshot.stats;
  document.getElementById("ram").textContent = ram_total
    ? `${gb(ram_used)} / ${gb(ram_total)} GB`
    : "—";
  renderSystem();
  renderLibrary();
  if (state.page === "game" && !gameById(state.game)) showPage("library");
  updateGamePage();
  renderPlaytime();
  return true;
}

/** Fetches fresh data after an action and redraws whatever is showing. */
async function reload() {
  state.revision += 1;
  state.draft = null;
  await load();
  renderSettings();
  renderGame();
  renderControl();
  renderTools();
  renderStats();
}

async function refresh() {
  try {
    const before = locations();
    const first = !state.snapshot;
    if (await load()) {
      if (first) {
        invoke("release_notes")
          .then((notes) => {
            state.notes = notes;
            renderSettings();
          })
          .catch(() => {});
        showPage(state.page);
        if (state.snapshot.preferences.check_updates) checkForUpdate(false);
      }
      else if (before !== locations()) {
        if (state.page === "game") renderGame();
        else if (state.section === "games") renderSettings();
      } else drawPreview();
    }
    await showMaximized();
  } finally {
    setTimeout(refresh, 1000);
  }
}

// ---------- right-click menu ----------

const menu = document.getElementById("menu");

function closeMenu() {
  menu.hidden = true;
}

/** An entry; `checked` makes it a tick box. */
function item(label, action, { checked, disabled } = {}) {
  return h(
    "button",
    {
      type: "button",
      role: checked === undefined ? "menuitem" : "menuitemcheckbox",
      "aria-checked": checked === undefined ? "false" : String(checked),
      disabled,
      onclick: () => {
        closeMenu();
        action();
      },
    },
    label,
  );
}

const divider = () => h("hr", {});

/** Saves an app-wide choice made from the menu. */
async function choose(change) {
  await savePreferences(change);
  renderSettings();
  renderGame();
  renderControl();
  renderPlaytime();
  renderTools();
  renderStats();
  renderPads();
}

function gameMenu(id) {
  const game = gameById(id);
  const installed = game.status === "ready" || game.status === "running";
  const onPage = state.page === "game" && state.game === id;
  const picture = async (command) => {
    if ((await call(command, { id }, game)) === false) return;
    state.art.delete(id);
    await reload();
  };
  // Forgetting hours cannot be undone, so it takes a second click.
  const reset = item(t("menu.resetTime"), () => resetPlaytime(id), {
    disabled: !game.played.sessions,
  });
  const confirmReset = (event) => {
    if (reset.classList.contains("armed")) return;
    event.stopImmediatePropagation();
    reset.classList.add("armed");
    reset.textContent = t("menu.confirm");
  };
  reset.addEventListener("click", confirmReset, { capture: true });

  return [
    h("header", { dir: "auto" }, nameOf(game)),
    installed
      ? item(`▶  ${t("game.play")}`, () => launch(id), { disabled: game.status !== "ready" })
      : item(t("game.folder"), () => locate(gameById(id), true)),
    installed ? null : item(t("game.file"), () => locate(gameById(id), false)),
    onPage ? null : item(t("menu.open"), () => openGame(id)),
    item(t("menu.pin"), () => setFavorite(id, !gameById(id).favorite), { checked: game.favorite }),
    item(t("overlay.enabled"), () => saveOverlay(id, { enabled: !gameById(id).overlay.enabled }), {
      checked: game.overlay.enabled,
    }),
    item(t("game.customize"), () => openGame(id, "overlay")),
    item(t("fill.title"), () => setFillScreen(id, !gameById(id).fill_screen), {
      checked: game.fill_screen,
      disabled: game.status === "running",
    }),
    divider(),
    item(t("menu.picture"), () => picture("pick_art")),
    game.page.art ? item(t("page.builtIn"), () => picture("clear_art")) : null,
    item(t("menu.look"), () => openGame(id, "customize")),
    divider(),
    reset,
    game.listed ? item(t("menu.remove"), () => removeGame(id)) : null,
    onPage ? item(t("game.back"), () => showPage("library")) : null,
  ];
}

function appMenu() {
  const preferences = state.snapshot.preferences;
  const toggle = (label, key) =>
    item(t(label), () => choose({ [key]: !preferences[key] }), { checked: preferences[key] });
  return [
    item(t("nav.library"), () => showPage("library")),
    item(t("nav.playtime"), () => showPage("playtime")),
    item(t("nav.settings"), () => showPage("settings")),
    divider(),
    h(
      "div",
      { className: "palette" },
      Object.entries(THEMES).map(([name, [background, , , accent]]) =>
        h("button", {
          type: "button",
          role: "menuitemradio",
          "aria-checked": String(preferences.theme === name),
          "aria-label": t(`theme.${name}`),
          title: t(`theme.${name}`),
          style: `--t-bg: ${background}; --t-accent: ${accent}`,
          onclick: () => {
            closeMenu();
            choose({ theme: name, accent });
          },
        }),
      ),
    ),
    toggle("appearance.glass", "glass"),
    item(
      t("menu.compact"),
      () => choose({ card_size: preferences.card_size === "compact" ? "large" : "compact" }),
      { checked: preferences.card_size === "compact" },
    ),
    toggle("appearance.dashboard", "show_dashboard"),
    toggle("appearance.motion", "reduce_motion"),
    item(preferences.language === "fa" ? "English" : "فارسی", () =>
      choose({ language: preferences.language === "fa" ? "en" : "fa" }),
    ),
    divider(),
    item(t("menu.fullscreen"), async () =>
      appWindow.setFullscreen(!(await appWindow.isFullscreen())),
    ),
    item(t("update.check"), () => checkForUpdate(true)),
    item(t("settings.appearance"), () => openSettings("appearance")),
  ];
}

window.addEventListener("contextmenu", (event) => {
  // Text fields keep the system's copy and paste menu.
  if (event.target.closest("input[type=text], input[type=number], textarea")) return;
  event.preventDefault();
  if (!state.snapshot || updateDialog.open || menu.contains(event.target)) return;
  const id =
    event.target.closest("[data-game]")?.dataset.game ??
    (state.page === "game" ? state.game : undefined);
  menu.replaceChildren(...(id ? gameMenu(id) : appMenu()).filter(Boolean));
  menu.hidden = false;
  // At the pointer, pushed back inside the window.
  const x = Math.min(event.clientX, innerWidth - menu.offsetWidth - 8);
  const y = Math.min(event.clientY, innerHeight - menu.offsetHeight - 8);
  menu.style.left = `${Math.max(8, x)}px`;
  menu.style.top = `${Math.max(8, y)}px`;
  menu.focus();
});
window.addEventListener("pointerdown", (event) => {
  if (!menu.contains(event.target)) closeMenu();
});
for (const name of ["blur", "resize", "wheel"]) {
  window.addEventListener(name, (event) => {
    // `blur` and `resize` come from the window, which is not a node.
    if (!(event.target instanceof Node && menu.contains(event.target))) closeMenu();
  });
}
menu.tabIndex = -1;
menu.addEventListener("keydown", (event) => {
  const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
  if (!step) return;
  event.preventDefault();
  const entries = [...menu.querySelectorAll("button:enabled")];
  const at = entries.indexOf(document.activeElement);
  const next = at < 0 && step < 0 ? entries.length - 1 : at + step;
  entries[(next + entries.length) % entries.length]?.focus();
});

// ---------- window ----------

/** The middle title bar button says what it will do next. */
async function showMaximized() {
  const maximized = await appWindow.isMaximized();
  document.body.classList.toggle("maximized", maximized);
  const button = document.getElementById("maximize");
  button.title = t(maximized ? "window.restore" : "window.maximize");
  button.setAttribute("aria-label", button.title);
}

for (const button of document.querySelectorAll("nav button")) {
  button.addEventListener("click", () => showPage(button.dataset.page));
}
document.getElementById("minimize").addEventListener("click", () => appWindow.minimize());
document.getElementById("close").addEventListener("click", () => appWindow.close());
document.getElementById("maximize").addEventListener("click", async () => {
  if (await appWindow.isFullscreen()) await appWindow.setFullscreen(false);
  else await appWindow.toggleMaximize();
});
window.addEventListener("keydown", async (event) => {
  const { activeElement } = document;
  const typing = activeElement?.matches("input[type=text], select");
  if (event.key === "Escape" && !menu.hidden) {
    closeMenu();
    return;
  }
  if (event.key === "Escape" && state.page === "game" && !updateDialog.open && !typing) {
    showPage("library");
  }
  if (event.key !== "F11") return;
  event.preventDefault();
  await appWindow.setFullscreen(!(await appWindow.isFullscreen()));
});
window.addEventListener("resize", async () => {
  drawPreview();
  await showMaximized();
});

// Ctrl+F goes to the library's search; Escape empties it.
addEventListener("keydown", (event) => {
  const search = document.getElementById("search");
  if (state.page !== "library") return;
  if (event.ctrlKey && event.code === "KeyF") {
    event.preventDefault();
    search.focus();
    search.select();
  } else if (event.key === "Escape" && event.target === search) {
    search.value = "";
    search.dispatchEvent(new Event("input"));
  }
});

document.getElementById("search").addEventListener("input", () => {
  if (state.snapshot) renderLibrary();
});
document.getElementById("add-game").addEventListener("click", addGame);

document.getElementById("sort").addEventListener("change", (event) => {
  savePreferences({ library_sort: event.target.value });
});

showPage("library");
refresh();
pollCheats();
