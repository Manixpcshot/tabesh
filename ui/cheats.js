// The cheats of each game as sections of controls, drawn the same way on a
// game's Cheats tab and in the Alt+W menu.

const BROTATO_STATS = [
  "max_hp",
  "hp_regeneration",
  "lifesteal",
  "percent_damage",
  "melee_damage",
  "ranged_damage",
  "elemental_damage",
  "attack_speed",
  "crit_chance",
  "engineering",
  "range",
  "armor",
  "dodge",
  "speed",
  "luck",
  "harvesting",
  "xp_gain",
];

/** Keeps "+100" and "×2" from turning round in a right-to-left line. */
const ltr = (text) => `\u2066${text}\u2069`;

/**
 * `actions`: `t(key)`, `set(key, value)`, `act(action, value)` and
 * `type(code)`. Returns `[{ id, icon, nodes }]`.
 */
function cheatSections(id, view, actions) {
  const { t, set, act } = actions;
  const { settings } = view;
  const toggle = (key, hotkey) =>
    row(
      t(`cheat.${key}`),
      named(
        switchControl("", settings[key], (value) => set(key, value)),
        t(`cheat.${key}`),
      ),
      hotkey ? `${t(`cheat.${key}.hint`)} (${hotkey})` : t(`cheat.${key}.hint`),
    );
  const choice = (key, values) =>
    row(
      t(`cheat.${key}`),
      segmented(
        values.map((value) => [value, ltr(`×${value}`)]),
        settings[key],
        (value) => set(key, value),
      ),
    );
  // Buttons do something only inside a running game.
  const button = (label, action, value, wave) =>
    h(
      "button",
      {
        type: "button",
        disabled: !(wave ? view.in_wave : view.in_run),
        onclick: () => act(action, value),
      },
      label,
    );
  const buttons = (label, list, hint) =>
    row(label, h("div", { className: "buttons" }, list), hint);
  const section = (name, icon, ...nodes) => ({ id: name, icon, nodes });

  if (view.kind === "typed") return typedSections(view, actions);

  if (id === "muck") {
    return [
      section(
        "player",
        "♥",
        toggle("god"),
        toggle("stamina"),
        toggle("infinite_jumps"),
        choice("speed", [1, 1.5, 2, 3]),
        choice("jump", [1, 1.5, 2, 3]),
      ),
      section(
        "combat",
        "⚔",
        toggle("one_hit"),
        toggle("arrows"),
        buttons(t("cheat.enemies"), button(t("cheat.kill_all"), "kill_all", 0)),
      ),
      section(
        "money",
        "◆",
        buttons(
          t("cheat.coins"),
          [100, 1000, 10000].map((value) => button(ltr(`+${value}`), "gold", value)),
        ),
        toggle("free_chests"),
        toggle("free_craft"),
        buttons(
          t("cheat.best_gear"),
          button(t("cheat.add"), "best_gear", 0),
          t("cheat.best_gear.hint"),
        ),
        buttons(
          t("cheat.fill_stacks"),
          button(t("cheat.fill"), "fill_stacks", 0),
          t("cheat.fill_stacks.hint"),
        ),
        buttons(
          t("cheat.powerups"),
          [
            ...[1, 10].map((value) => button(ltr(`+${value}`), "powerups", value)),
            button(t("cheat.every_powerup"), "all_powerups", 0),
          ],
          t("cheat.powerups.hint"),
        ),
      ),
      section(
        "world",
        "☀",
        toggle("always_day"),
        buttons(t("cheat.morning"), button(t("cheat.now"), "morning", 0)),
        buttons(t("cheat.night"), button(t("cheat.now"), "night", 0)),
      ),
    ];
  }

  return [
    section("player", "♥", toggle("god", "F1"), choice("speed", [1, 1.5, 2, 3])),
    section("combat", "⚔", toggle("one_hit", "F4"), buttons(
      t("cheat.wave"),
      [button(t("cheat.kill_all"), "kill_all", 0, true), button(t("cheat.end_wave"), "end_wave", 0, true)],
      "F7",
    )),
    section(
      "money",
      "◆",
      toggle("materials", "F2"),
      choice("multiplier", [1, 2, 5, 10, 50]),
      buttons(
        t("cheat.gold"),
        [100, 1000, 10000].map((value) => button(ltr(`+${value}`), "gold", value)),
        "F3: +1000",
      ),
      toggle("magnet", "F5"),
      buttons(
        t("cheat.legendary_items"),
        [1, 5].map((value) => button(ltr(`+${value}`), "items", value)),
      ),
      buttons(
        t("cheat.legendary_weapon"),
        button(t("cheat.add"), "weapon", 1),
        t("cheat.legendary_weapon.hint"),
      ),
      buttons(t("cheat.weapon_slot"), button(ltr("+1"), "slot", 1)),
    ),
    section(
      "world",
      "☀",
      toggle("freeze_timer", "F6"),
      choice("game_speed", [0.5, 1, 1.5, 2, 3]),
    ),
    section(
      "stats",
      "▲",
      buttons(
        t("cheat.level"),
        [1, 5].map((value) => button(ltr(`+${value}`), "level", value, true)),
        `${t("cheat.level.hint")} (F8)`,
      ),
      h(
        "div",
        { className: "buttons stats" },
        BROTATO_STATS.map((stat) => button(`${t(`stat.${stat}`)} ${ltr("+10")}`, `stat_${stat}`, 10)),
      ),
    ),
  ];
}

const GROUP_ICONS = {
  setup: "⚙",
  player: "♥",
  money: "◆",
  wanted: "★",
  combat: "⚔",
  horses: "♞",
  vehicles: "✈",
  world: "☀",
};

/** One row per code of the game's own, grouped. */
function typedSections(view, { t, type }) {
  const groups = new Map();
  for (const code of view.codes) {
    if (!groups.has(code.group)) groups.set(code.group, []);
    const name = t(code.label ? `label.${code.label}` : `code.${view.how}.${code.id}`);
    groups.get(code.group).push(
      h(
        "div",
        { className: "row" },
        h(
          "div",
          {},
          h("b", {}, name),
          h("p", {}, h("code", { dir: "ltr" }, code.code), code.newspaper ? ` · ${t("cheats.newspaper")}` : ""),
          code.newspaper ? h("p", {}, t(`paper.${code.id}`)) : "",
        ),
        h(
          "button",
          { type: "button", disabled: !view.running, "aria-label": name, onclick: () => type(code.id) },
          t("cheats.activate"),
        ),
      ),
    );
  }
  return [...groups].map(([name, nodes]) => ({ id: name, icon: GROUP_ICONS[name], nodes }));
}

/** What to say above the controls. */
function cheatStatus(id, view) {
  if (view.kind === "typed") return view.running ? `typed.${view.how}` : "start";
  return view.connected ? "connected" : view.running ? "restart" : "waiting";
}

/** What the master switch does, or why it cannot. */
function cheatHint(view) {
  if (view.install === "taken") return "error.cheats_taken";
  return `cheats.masterHint.${view.kind}`;
}
