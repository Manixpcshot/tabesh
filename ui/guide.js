// The Guide page: which games have cheats, and where games can be got.
// Uses `state`, `t`, `call`, `openGame` and `nameOf` from app.js. The links are
// opened by id; updater.rs holds the addresses.

const STORES = [
  ["world", [["steam", "Steam"], ["epic", "Epic Games Store"], ["gog", "GOG"], ["humble", "Humble Bundle"], ["fanatical", "Fanatical"], ["gmg", "Green Man Gaming"]]],
  ["free", [["epic-free", "Epic Games"], ["steam-free", "Steam"], ["itch", "itch.io"]]],
  ["iran", [["cdkey", "CDKey.ir"], ["matrixgame", "ماتریکس گیم"], ["softcard", "سافت‌کارد"]]],
];

const guide = { tab: "cheats", supported: null, search: "" };

/** A steady colour for a name, so each card keeps its own. */
function hueOf(text) {
  return [...text].reduce((hue, c) => (hue * 31 + c.codePointAt(0)) % 360, 7);
}

/** The first letter on a coloured square, in place of a logo. */
function monogram(name) {
  return h("span", { className: "monogram", style: `--hue: ${hueOf(name)}`, "aria-hidden": "true" }, [...name][0]);
}

function guideHero(owned) {
  const count = (guide.supported ?? []).reduce((sum, name) => sum + name.split(" · ").length, 0);
  const stat = (value, label) => h("div", {}, h("b", {}, String(value)), h("span", {}, t(label)));
  return h(
    "header",
    { className: "guide-hero" },
    h("div", { className: "title" }, h("h2", {}, t("nav.guide")), h("p", {}, t("guide.tagline"))),
    h("div", { className: "numbers" }, stat(count, "guide.countAll"), stat(owned.length, "guide.countOwned"), stat("Alt+W", "guide.countKey")),
  );
}

/** Every game with codes, narrowed as the player types. */
function guideAll() {
  const chips = (guide.supported ?? [])
    .toSorted((a, b) => a.localeCompare(b))
    .map((name) => h("span", { style: `--hue: ${hueOf(name)}` }, name));
  const empty = h("p", { className: "hint" }, t("guide.noMatch"));
  const filter = () => {
    const wanted = guide.search.trim().toLowerCase();
    for (const chip of chips) chip.hidden = !chip.textContent.toLowerCase().includes(wanted);
    empty.hidden = chips.some((chip) => !chip.hidden);
  };
  const search = h("input", {
    type: "search",
    value: guide.search,
    placeholder: t("guide.search"),
    "aria-label": t("guide.search"),
    oninput: (e) => {
      guide.search = e.target.value;
      filter();
    },
  });
  filter();
  return h(
    "section",
    { className: "group" },
    h("div", { className: "guide-head" }, h("h4", {}, t("guide.all")), search),
    h("div", { className: "game-chips", dir: "ltr" }, chips),
    empty,
  );
}

function guideCheats(owned) {
  return [
    h(
      "ol",
      { className: "guide-steps" },
      ["guide.step1", "guide.step2", "guide.step3"].map((key, i) => h("li", {}, h("b", {}, String(i + 1)), h("span", {}, t(key)))),
    ),
    h(
      "section",
      { className: "group" },
      h("h4", {}, t("guide.owned")),
      owned.length
        ? h(
            "div",
            { className: "guide-games" },
            owned.map((game) => {
              const card = h(
                "button",
                { type: "button", onclick: () => openGame(game.id, "cheats") },
                h("b", { dir: "auto" }, nameOf(game)),
                h("span", {}, t(game.status === "not_installed" ? "library.missing" : "library.installed")),
                h("i", {}, `★ ${t("guide.open")}`),
              );
              card.dataset.status = game.status;
              dress(card, game);
              return card;
            }),
          )
        : h("p", { className: "hint" }, t("guide.none")),
    ),
    guideAll(),
  ];
}

function guideStores() {
  return [
    h("p", { className: "hint" }, t("guide.storesHint")),
    STORES.map(([group, stores]) =>
      h(
        "section",
        { className: "group" },
        h("h4", {}, t(`guide.${group}`)),
        h(
          "div",
          { className: "guide-stores" },
          stores.map(([id, name]) => {
            const open = h(
              "button",
              { type: "button", onclick: () => call("open_store", { id }).catch(() => {}) },
              monogram(name),
              h("b", {}, name),
              h("span", {}, t(`guide.store.${id}`)),
              h("i", {}, `${t("guide.visit")} ↗`),
            );
            return open;
          }),
        ),
      ),
    ),
  ];
}

async function renderGuide() {
  if (state.page !== "guide" || !state.snapshot) return;
  guide.supported ??= await invoke("cheat_games").catch(() => null);
  if (state.page !== "guide") return;
  const owned = state.snapshot.games.filter((game) => game.cheats);
  document.getElementById("guide").replaceChildren(
    ...[
      guideHero(owned),
      segmented(
        ["cheats", "stores"].map((tab) => [tab, t(`guide.tab.${tab}`)]),
        guide.tab,
        (tab) => {
          guide.tab = tab;
          renderGuide();
        },
      ),
      guide.tab === "cheats" ? guideCheats(owned) : guideStores(),
    ].flat(Infinity),
  );
}
