// The launcher UI. Game facts come from Rust; this file only draws them.
const { invoke } = window.__TAURI__.core;

const STATUS = {
  not_installed: "نصب نیست",
  ready: "آمادهٔ اجرا",
  running: "در حال اجرا",
};

const cards = new Map();
let toastTimer;

function toast(message) {
  const element = document.getElementById("toast");
  element.textContent = message;
  element.classList.add("visible");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => element.classList.remove("visible"), 3500);
}

async function call(command, args) {
  try {
    return await invoke(command, args);
  } catch (error) {
    toast(String(error));
    throw error;
  }
}

function createCard(game, widgets) {
  const root = document.getElementById("card").content.firstElementChild.cloneNode(true);
  const find = (selector) => root.querySelector(selector);
  const card = { root, find, game };
  root.dataset.game = game.id;
  find("h2").textContent = game.title;

  const save = async (change) => {
    Object.assign(card.game.overlay, change);
    render(card, card.game);
    await call("set_overlay", { id: game.id, overlay: card.game.overlay });
  };

  find(".play").addEventListener("click", async () => {
    await call("launch_game", { id: game.id });
    toast(`لانچر ${game.title} در حال باز شدن است…`);
  });
  find(".enabled").addEventListener("change", (e) => save({ enabled: e.target.checked }));
  find(".opacity").addEventListener("change", (e) => save({ opacity: Number(e.target.value) }));
  for (const button of root.querySelectorAll("[data-corner]")) {
    button.addEventListener("click", () => save({ corner: button.dataset.corner }));
  }
  for (const widget of widgets) {
    const label = document.createElement("label");
    const box = document.createElement("input");
    box.type = "checkbox";
    box.dataset.widget = widget.id;
    box.addEventListener("change", () => {
      const hidden = new Set(card.game.overlay.hidden_widgets);
      if (box.checked) hidden.delete(widget.id);
      else hidden.add(widget.id);
      save({ hidden_widgets: [...hidden] });
    });
    label.append(box, ` ${widget.name}`);
    find(".widgets").append(label);
  }
  find(".preview").addEventListener("click", () => call("preview_overlay", { id: game.id }));

  for (const feature of game.features) {
    const item = document.createElement("li");
    item.textContent = feature.available ? feature.title : `${feature.title} · به‌زودی`;
    find(".features").append(item);
  }
  return card;
}

function render(card, game) {
  card.game = game;
  const { find, root } = card;
  const status = game.status;
  root.dataset.status = status ?? "scanning";
  find(".status").textContent = STATUS[status] ?? "در حال بررسی…";
  find(".source").textContent = game.source ? `از طریق ${game.source}` : "";
  find(".note").textContent = status === "not_installed" ? (game.note ?? "") : "";

  const play = find(".play");
  play.disabled = status !== "ready";
  play.textContent = status === "running" ? "در حال اجرا" : "▶ اجرا";

  const { overlay } = game;
  // The overlay needs the game, but an enabled one can always be switched off.
  const toggle = find(".enabled");
  toggle.checked = overlay.enabled;
  toggle.disabled = status === "not_installed" && !overlay.enabled;
  const opacity = find(".opacity");
  if (document.activeElement !== opacity) opacity.value = overlay.opacity;
  for (const button of root.querySelectorAll("[data-corner]")) {
    button.setAttribute("aria-pressed", button.dataset.corner === overlay.corner);
  }
  for (const box of root.querySelectorAll("[data-widget]")) {
    box.checked = !overlay.hidden_widgets.includes(box.dataset.widget);
  }
}

async function refresh() {
  try {
    const snapshot = await invoke("snapshot");
    document.getElementById("ram").textContent = snapshot.ram ?? "—";
    document.getElementById("version").textContent = `v${snapshot.version}`;
    const list = document.getElementById("games");
    if (cards.size === 0) list.replaceChildren();
    for (const game of snapshot.games) {
      let card = cards.get(game.id);
      if (!card) {
        card = createCard(game, snapshot.widgets);
        cards.set(game.id, card);
        list.append(card.root);
      }
      render(card, game);
    }
  } finally {
    setTimeout(refresh, 1000);
  }
}

refresh();
