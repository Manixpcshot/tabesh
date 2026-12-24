// The Guide page: which games have cheats, and where games can be got.
// Uses `state`, `t`, `call`, `openGame` and `nameOf` from app.js. The links are
// opened by id; updater.rs holds the addresses.

const STORES = [
  ["world", [["steam", "Steam"], ["epic", "Epic Games Store"], ["gog", "GOG"], ["humble", "Humble Bundle"], ["fanatical", "Fanatical"], ["gmg", "Green Man Gaming"]]],
  ["free", [["epic-free", "Epic Games"], ["steam-free", "Steam"], ["itch", "itch.io"]]],
  ["iran", [["cdkey", "CDKey.ir"], ["matrixgame", "ماتریکس گیم"], ["softcard", "سافت‌کارد"]]],
];

const guide = { tab: "cheats", supported: null };

function guideCheats() {
  const owned = state.snapshot.games.filter((game) => game.cheats);
  return [
    h("p", { className: "hint" }, t("guide.cheatsHow")),
    h(
      "section",
      { className: "group" },
      h("h4", {}, t("guide.owned")),
      h(
        "div",
        { className: "sheet" },
        owned.length
          ? owned.map((game) =>
              row(
                nameOf(game),
                h("button", { type: "button", onclick: () => openGame(game.id, "cheats") }, t("guide.open")),
                t(game.status === "not_installed" ? "library.missing" : "library.installed"),
              ),
            )
          : h("p", { className: "hint" }, t("guide.none")),
      ),
    ),
    h(
      "section",
      { className: "group" },
      h("h4", {}, t("guide.all")),
      h("div", { className: "sheet" }, (guide.supported ?? []).map((name) => h("div", { className: "row", dir: "ltr" }, name))),
    ),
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
          { className: "sheet" },
          stores.map(([id, name]) => {
            const open = h("button", { type: "button", onclick: () => call("open_store", { id }).catch(() => {}) }, t("guide.visit"));
            open.setAttribute("aria-label", `${t("guide.visit")}: ${name}`);
            return row(name, open, t(`guide.store.${id}`));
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
  document.getElementById("guide").replaceChildren(
    ...[
      h("h2", {}, t("nav.guide")),
      segmented(
        ["cheats", "stores"].map((tab) => [tab, t(`guide.tab.${tab}`)]),
        guide.tab,
        (tab) => {
          guide.tab = tab;
          renderGuide();
        },
      ),
      guide.tab === "cheats" ? guideCheats() : guideStores(),
    ].flat(Infinity),
  );
}
