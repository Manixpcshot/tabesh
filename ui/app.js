// The launcher UI. Game facts and settings come from Rust; this file draws them.
const { invoke } = window.__TAURI__.core;
const appWindow = window.__TAURI__.window.getCurrentWindow();

const SECTIONS = ["general", "appearance", "overlay", "games", "about"];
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
};

const state = {
  snapshot: null,
  page: "library",
  section: "general",
  game: "gta-v",
  /** Bumped on every change, so a snapshot requested earlier is not applied. */
  revision: 0,
  /** A slider value that is being dragged and not saved yet. */
  draft: null,
  /** Games whose launcher was just asked to start them. */
  launching: new Set(),
  /** The newer release, if one was found. */
  update: null,
  updating: false,
};
const cards = new Map();
let toastTimer;

// ---------- helpers ----------

function t(key, values = {}) {
  const language = state.snapshot?.preferences.language === "fa" ? "fa" : "en";
  const text = STRINGS[language][key] ?? STRINGS.en[key] ?? key;
  return text.replace(/\{(\w+)\}/g, (_, name) => values[name] ?? "");
}

/** Builds an element. Text is always set as text, never parsed as HTML. */
function h(tag, props = {}, ...children) {
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(props)) {
    if (name.startsWith("on")) element.addEventListener(name.slice(2), value);
    else if (name in element && name !== "list") element[name] = value;
    else element.setAttribute(name, value);
  }
  element.append(...children.flat().filter((c) => c !== null && c !== undefined && c !== false));
  return element;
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

const gameById = (id) => state.snapshot.games.find((game) => game.id === id);

// Takes the id, not the game: every poll replaces the snapshot, so an object
// kept from an earlier render is out of date.
async function saveOverlay(id, change) {
  state.revision += 1;
  state.draft = null;
  const game = gameById(id);
  Object.assign(game.overlay, change);
  renderLibrary();
  await call("set_overlay", { id: game.id, overlay: game.overlay });
}

async function savePreferences(change) {
  state.revision += 1;
  Object.assign(state.snapshot.preferences, change);
  applyPreferences();
  renderSystem();
  await call("set_preferences", { preferences: state.snapshot.preferences });
}

async function locate(game, folder) {
  const added = await call("pick_game_path", { id: game.id, folder }, game);
  if (!added) return;
  toast(t("game.added", { game: game.title }));
  await reload();
}

/** A launcher can take a while to show the game; do not ask it twice. */
async function launch(id) {
  if (state.launching.has(id)) return;
  const game = gameById(id);
  state.launching.add(id);
  renderLibrary();
  const release = () => {
    state.launching.delete(id);
    renderLibrary();
  };
  try {
    await call("launch_game", { id }, game);
  } catch {
    release();
    return;
  }
  setTimeout(release, 10000);
  toast(t("game.launching", { game: game.title }));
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
  for (const card of cards.values()) card.remove();
  cards.clear();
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
      h("div", {}, h("h3", { dir: "ltr" }, game.title), h("p", { className: "source" })),
    ),
    h(
      "div",
      { className: "body" },
      h("p", { className: "note" }),
      h(
        "div",
        { className: "actions when-installed" },
        h("button", {
          type: "button",
          className: "primary play",
          onclick: () => launch(game.id),
        }),
        switchControl(t("game.overlay"), false, (enabled) =>
          saveOverlay(game.id, { enabled }),
        ),
        h(
          "button",
          {
            type: "button",
            className: "icon",
            title: t("game.customize"),
            "aria-label": t("game.customize"),
            onclick: () => openSettings("overlay", game.id),
          },
          "⚙",
        ),
      ),
      h(
        "div",
        { className: "actions when-missing" },
        h(
          "button",
          {
            type: "button",
            className: "primary locate",
            onclick: () => card.classList.add("locating"),
          },
          t("game.locate"),
        ),
        h(
          "button",
          { type: "button", className: "choice", onclick: () => locate(gameById(game.id), true) },
          t("game.folder"),
        ),
        h(
          "button",
          { type: "button", className: "choice", onclick: () => locate(gameById(game.id), false) },
          t("game.file"),
        ),
      ),
      h(
        "ul",
        { className: "features" },
        game.features.map((feature) =>
          h(
            "li",
            { title: t("feature.single") },
            t(`feature.${feature.kind}`) + (feature.available ? "" : ` · ${t("feature.soon")}`),
          ),
        ),
      ),
    ),
  );
  card.dataset.game = game.id;
  card.style.setProperty("--accent", GAME_COLORS[game.id] ?? "var(--ui-accent)");
  card.style.setProperty("--art", `url("assets/${game.id}.jpg")`);
  return card;
}

function updateCard(card, game) {
  const status = game.status ?? "scanning";
  const installed = status === "ready" || status === "running";
  card.dataset.status = status;
  if (installed) card.classList.remove("locating");
  card.querySelector(".status").textContent = t(`status.${status}`);
  card.querySelector(".source").textContent = sourceText(game);
  card.querySelector(".note").textContent = game.note ? t(`note.${game.note}`) : "";
  const play = card.querySelector(".play");
  play.disabled = status !== "ready" || state.launching.has(game.id);
  play.textContent = status === "running" ? t("game.running") : `▶  ${t("game.play")}`;
  card.querySelector(".switch input").checked = game.overlay.enabled;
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

/** Things that keep a part of the overlay from working, and what to do. */
function notices(stats, preferences) {
  const list = [];
  if (!stats.fps_allowed && !stats.rtss) {
    list.push(["fps.blocked", h("button", { type: "button", onclick: allowFps }, t("fps.allow"))]);
  }
  if (!stats.rtss && (stats.exclusive || preferences.renderer === "rtss")) {
    list.push([stats.exclusive ? "system.exclusive" : "system.noRtss", null]);
  }
  return list;
}

let shownNotices;

function renderSystem() {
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

  for (const spec of TILES) {
    const tile = section.querySelector(`[data-tile="${spec.id}"]`);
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

/** Installed games first (running ones leading), then the rest. */
function renderLibrary() {
  const { games } = state.snapshot;
  if (games.some((game) => game.status === null)) return;
  document.querySelector(".loading").hidden = true;
  const rank = { running: 0, ready: 1, not_installed: 2 };
  const sorted = [...games].sort((a, b) => rank[a.status] - rank[b.status]);

  for (const group of ["installed", "missing"]) {
    const section = document.querySelector(`[data-group="${group}"]`);
    const grid = section.querySelector(".grid");
    const members = sorted.filter((g) => (g.status !== "not_installed") === (group === "installed"));
    section.hidden = members.length === 0;
    section.querySelector("small").textContent = members.length;
    // Groups share a row in a wide window, in proportion to their cards.
    section.style.setProperty("--n", members.length);
    members.forEach((game, index) => {
      if (!cards.has(game.id)) cards.set(game.id, createCard(game));
      const card = cards.get(game.id);
      // Only move cards that are out of place, to keep keyboard focus.
      if (grid.children[index] !== card) grid.insertBefore(card, grid.children[index] ?? null);
      updateCard(card, game);
    });
  }
}

// ---------- settings controls ----------

function switchControl(label, checked, onchange) {
  return h(
    "label",
    { className: "switch" },
    h("input", { type: "checkbox", checked, onchange: (e) => onchange(e.target.checked) }),
    h("span", { className: "track" }),
    h("span", {}, label),
  );
}

function row(label, control, hint) {
  return h(
    "div",
    { className: "row" },
    h("div", {}, h("b", {}, label), hint ? h("p", {}, hint) : null),
    control,
  );
}

function segmented(options, selected, onpick) {
  return h(
    "div",
    { className: "segmented" },
    options.map(([value, label]) =>
      h(
        "button",
        {
          type: "button",
          "aria-pressed": String(value === selected),
          onclick: () => onpick(value),
        },
        label,
      ),
    ),
  );
}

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

function generalSection() {
  const preferences = state.snapshot.preferences;
  const save = async (change) => {
    await savePreferences(change);
    renderSettings();
  };
  return [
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
    row(
      t("general.minimize"),
      switchControl("", preferences.minimize_on_launch, (on) => save({ minimize_on_launch: on })),
      t("general.minimizeHint"),
    ),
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
      t("general.fps"),
      state.snapshot.stats.fps_allowed
        ? h("span", { className: "hint" }, t("general.fpsReady"))
        : h("button", { type: "button", onclick: allowFps }, t("fps.allow")),
      t("general.fpsHint"),
    ),
    row(
      t("general.refresh"),
      select(
        [250, 500, 1000, 2000].map((ms) => [String(ms), t("refresh.ms", { value: ms / 1000 })]),
        String(preferences.refresh_ms),
        (ms) => save({ refresh_ms: Number(ms) }),
      ),
    ),
  ];
}

function appearanceSection() {
  const preferences = state.snapshot.preferences;
  const save = async (change) => {
    await savePreferences(change);
    renderSettings();
  };
  return [
    row(
      t("appearance.accent"),
      swatches(ACCENTS, preferences.accent, (accent) => save({ accent })),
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
    row(
      t("appearance.motion"),
      switchControl("", preferences.reduce_motion, (on) => save({ reduce_motion: on })),
      t("appearance.motionHint"),
    ),
    row(
      t("appearance.dashboard"),
      switchControl("", preferences.show_dashboard, (on) => save({ show_dashboard: on })),
      t("appearance.dashboardHint"),
    ),
  ];
}

function overlaySection() {
  const game = gameById(state.game);
  const overlay = game.overlay;
  const save = async (change) => {
    await saveOverlay(game.id, change);
    renderSettings();
  };
  // Sliders redraw only the preview while dragging, so they keep the pointer.
  const range = (key, limits) =>
    slider(
      overlay[key],
      limits,
      (value) => {
        state.draft = { id: game.id, change: { [key]: value } };
        gameById(game.id).overlay[key] = value;
        drawPreview();
      },
      (value) => saveOverlay(game.id, { [key]: value }),
    );

  const hidden = state.snapshot.widgets.filter((id) => !overlay.widgets.includes(id));
  const widgetRow = (id, index) => {
    const on = index >= 0;
    const move = (offset) => {
      const widgets = [...overlay.widgets];
      [widgets[index], widgets[index + offset]] = [widgets[index + offset], widgets[index]];
      save({ widgets });
    };
    const arrow = (offset, label, symbol) =>
      h(
        "button",
        {
          type: "button",
          className: "icon",
          "aria-label": t(label),
          disabled: !on || index + offset < 0 || index + offset >= overlay.widgets.length,
          onclick: () => move(offset),
        },
        symbol,
      );
    return h(
      "li",
      {},
      switchControl(t(`widget.${id}`), on, (checked) =>
        save({
          widgets: checked ? [...overlay.widgets, id] : overlay.widgets.filter((w) => w !== id),
        }),
      ),
      arrow(-1, "overlay.up", "↑"),
      arrow(1, "overlay.down", "↓"),
    );
  };

  const controls = h(
    "div",
    { className: "controls" },
    row(
      t("overlay.enabled"),
      switchControl("", overlay.enabled, (enabled) => save({ enabled })),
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
            "aria-pressed": String(anchor === overlay.corner),
            onclick: () => save({ corner: anchor }),
          }),
        ),
      ),
    ),
    row(t("overlay.marginX"), range("margin_x", { min: 0, max: 200, step: 4, unit: " px" })),
    row(t("overlay.marginY"), range("margin_y", { min: 0, max: 200, step: 4, unit: " px" })),
    row(t("overlay.scale"), range("scale", { min: 70, max: 200, step: 5, unit: "%" })),
    row(t("overlay.opacity"), range("opacity", { min: 30, max: 100, step: 5, unit: "%" })),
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
    row(
      t("overlay.background"),
      swatches(["#0c0e16", "#000000", "#14213d", "#2a1033"], overlay.background, (background) =>
        save({ background }),
      ),
    ),
    row(
      t("overlay.title"),
      switchControl("", overlay.show_title, (show_title) => save({ show_title })),
    ),
    row(
      t("overlay.bars"),
      switchControl("", overlay.show_bars, (show_bars) => save({ show_bars })),
    ),
    h("h4", {}, t("overlay.widgets")),
    h("p", { className: "hint" }, t("overlay.widgetsHint")),
    h(
      "ul",
      { className: "widgets" },
      overlay.widgets.map(widgetRow),
      hidden.map((id) => widgetRow(id, -1)),
    ),
  );

  const preview = h(
    "div",
    { className: "preview" },
    h("h4", {}, t("overlay.live")),
    h(
      "div",
      { className: "screen", dir: "ltr", style: `--art: url("assets/${game.id}.jpg")` },
      h("div", { className: "stage" }, h("div", { className: "hud" })),
    ),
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

  return [
    h(
      "div",
      { className: "tabs" },
      segmented(
        state.snapshot.games.map((g) => [g.id, g.title]),
        game.id,
        (id) => openSettings("overlay", id),
      ),
    ),
    h("div", { className: "editor" }, controls, preview),
  ];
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
  hud.style.background = overlay.background;
  hud.style.opacity = overlay.opacity / 100;
  hud.replaceChildren(
    ...(overlay.show_title
      ? [h("header", {}, bar ? "TABESH" : `TABESH  ·  ${game.title}`)]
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
  const x = {
    left: overlay.margin_x,
    center: (1280 - width) / 2,
    right: 1280 - width - overlay.margin_x,
  }[horizontal];
  const y = vertical === "top" ? overlay.margin_y : 720 - height - overlay.margin_y;
  hud.style.transform = `translate(${x}px, ${y}px) scale(${zoom})`;
  screen.querySelector(".stage").style.transform = `scale(${screen.clientWidth / 1280})`;
}

function gamesSection() {
  return [
    h("p", { className: "hint" }, t("games.hint")),
    ...state.snapshot.games.map((game) => {
      const found = game.status === "ready" || game.status === "running";
      return h(
        "div",
        { className: "location", "data-status": game.status },
        h(
          "div",
          {},
          h("b", {}, game.title),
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

function aboutSection() {
  return [
    h("h4", {}, "TABESH"),
    h("p", {}, t("about.version", { version: state.snapshot.version })),
    h("p", { className: "hint" }, t("about.text")),
    row(
      t("about.autoCheck"),
      switchControl("", state.snapshot.preferences.check_updates, (check_updates) =>
        savePreferences({ check_updates }),
      ),
      t("about.autoCheckHint"),
    ),
    h(
      "div",
      { className: "buttons" },
      h("button", { type: "button", onclick: () => checkForUpdate(true) }, t("update.check")),
    ),
  ];
}

// ---------- updates ----------

const updateDialog = document.getElementById("update");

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
  const { version, size } = state.update;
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
    await invoke("install_update", { version: state.update.version });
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

function renderSettings() {
  if (state.page !== "settings" || !state.snapshot) return;
  const sections = {
    general: generalSection,
    appearance: appearanceSection,
    overlay: overlaySection,
    games: gamesSection,
    about: aboutSection,
  };
  document.querySelector("#settings aside").replaceChildren(
    ...SECTIONS.map((section) =>
      h(
        "button",
        {
          type: "button",
          "aria-pressed": String(section === state.section),
          onclick: () => openSettings(section),
        },
        t(`settings.${section}`),
      ),
    ),
  );
  const panel = document.querySelector("#settings .panel");
  const scroll = panel.scrollTop;
  panel.replaceChildren(h("h2", {}, t(`settings.${state.section}`)), ...sections[state.section]());
  panel.scrollTop = scroll;
  drawPreview();
}

function showPage(page) {
  state.page = page;
  for (const element of document.querySelectorAll(".page")) element.hidden = element.id !== page;
  for (const button of document.querySelectorAll("nav button")) {
    button.setAttribute("aria-pressed", String(button.dataset.page === page));
  }
  renderSettings();
}

function openSettings(section, game = state.game) {
  state.draft = null;
  state.section = section;
  state.game = game;
  showPage("settings");
}

// ---------- data ----------

const locations = () =>
  JSON.stringify(state.snapshot?.games.map((g) => [g.status, g.source, g.note, g.manual_path]));

async function load() {
  const revision = state.revision;
  const snapshot = await invoke("snapshot");
  if (revision !== state.revision) return false;
  state.snapshot = snapshot;
  if (state.draft) Object.assign(gameById(state.draft.id).overlay, state.draft.change);
  applyPreferences();
  const { ram_used, ram_total } = snapshot.stats;
  document.getElementById("ram").textContent = ram_total
    ? `${gb(ram_used)} / ${gb(ram_total)} GB`
    : "—";
  renderSystem();
  renderLibrary();
  return true;
}

/** Fetches fresh data after an action and redraws whatever is showing. */
async function reload() {
  state.revision += 1;
  state.draft = null;
  await load();
  renderSettings();
}

async function refresh() {
  try {
    const before = locations();
    const first = !state.snapshot;
    if (await load()) {
      if (first) {
        showPage(state.page);
        if (state.snapshot.preferences.check_updates) checkForUpdate(false);
      }
      else if (state.section === "games" && before !== locations()) renderSettings();
      else if (state.section === "overlay") drawPreview();
    }
    await showMaximized();
  } finally {
    setTimeout(refresh, 1000);
  }
}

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
  if (event.key !== "F11") return;
  event.preventDefault();
  await appWindow.setFullscreen(!(await appWindow.isFullscreen()));
});
window.addEventListener("resize", async () => {
  drawPreview();
  await showMaximized();
});

showPage("library");
refresh();
