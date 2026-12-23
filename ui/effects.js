// The ready-made effects of the Control page. Tabesh draws them itself
// (crates/core/src/effects.rs) except "static", which is the device's own.
// Uses `rgb`, `rgbDo`, `rgbDevices` and `renderControl` from control.js.

const BASIC_EFFECTS = ["static", "breathe", "rainbow", "cycle", "fill", "wave", "comet", "twinkle", "pulse"];

const special = (name, groups, style, ...palette) => ({ id: name, name, groups, style, palette });
const SPECIAL_EFFECTS = [
  special("Aurora", ["calm", "nature"], "flow", "#00ffa0", "#00b4d8", "#5a2bd8"),
  special("Lava", ["nature", "energy"], "flow", "#ff2000", "#ff8a00", "#a00000"),
  special("Ocean", ["calm", "nature"], "flow", "#0040ff", "#00e0ff", "#0090c0"),
  special("Nebula", ["space"], "sparkle", "#3a0ca3", "#b5179e", "#4361ee"),
  special("Poison", ["energy"], "flow", "#30ff00", "#b0ff00", "#00a030"),
  special("Cotton Candy", ["calm"], "flow", "#ff8fd8", "#8fd8ff"),
  special("Phoenix", ["energy"], "sparkle", "#ff3c00", "#7b2cff", "#ffb000"),
  special("Cyberpunk", ["energy"], "flow", "#ff006e", "#ffd000", "#00e5ff"),
  special("Vaporwave", ["calm"], "flow", "#ff71ce", "#01cdfe", "#b967ff"),
  special("Sunset", ["nature", "calm"], "flow", "#ff5400", "#ff006e", "#8338ec"),
  special("Forest", ["nature"], "flow", "#0b8a2a", "#a7c957", "#1b5e20"),
  special("Sakura", ["nature", "calm"], "sparkle", "#ff6fa5", "#ffc2d1"),
  special("Galaxy", ["space"], "sparkle", "#10002b", "#5a189a", "#240090"),
  special("Starlight", ["space", "calm"], "sparkle", "#001060", "#0030a0"),
  special("Comet Storm", ["space", "energy"], "comet", "#ffffff", "#00c8ff", "#7b2cff"),
  special("Ice", ["calm", "nature"], "breathe", "#a0e9ff", "#ffffff", "#40a0ff"),
  special("Fire", ["energy", "nature"], "twinkle", "#ff5a00"),
  special("Police", ["energy"], "breathe", "#ff0000", "#0030ff"),
  special("Matrix", ["energy", "space"], "twinkle", "#00ff41"),
];

const EFFECT_GROUPS = ["all", "calm", "nature", "space", "energy"];
const FX_COLORS = ["#7b4dff", "#ff2d55", "#ff8a00", "#ffd000", "#00ff44", "#00d0ff", "#0040ff", "#ff4fd8", "#ff0000", "#ffffff"];
const RAINBOW = ["#ff0000", "#ffff00", "#00ff00", "#00ffff", "#0000ff", "#ff00ff"];

const fx = {
  color: "#7b4dff",
  brightness: 100,
  group: "all",
  more: false,
  editing: false,
  /** The chosen effect of each section, and what runs on each device. */
  chosen: {},
  running: {},
};

function ownEffects() {
  try {
    const saved = JSON.parse(localStorage.getItem("effects") ?? "[]");
    return Array.isArray(saved) ? saved : [];
  } catch {
    return [];
  }
}

const saveOwn = (list) => localStorage.setItem("effects", JSON.stringify(list));

const effectById = (id) =>
  [...SPECIAL_EFFECTS, ...ownEffects()].find((effect) => effect.id === id) ??
  { id, style: BASIC_EFFECTS.includes(id) ? id : "static" };

const atBrightness = (color) =>
  `#${[1, 3, 5]
    .map((at) => Math.round((parseInt(color.slice(at, at + 2), 16) * fx.brightness) / 100))
    .map((value) => value.toString(16).padStart(2, "0"))
    .join("")}`;

/** The devices a section's effects go to. */
const targetsOf = (part) =>
  (part === "all"
    ? rgbDevices()
    : [...devicesOf(part), ...(part === "case" ? rgbHeaders().map((header) => header.device) : [])]
  )
    .map((device) => device.index)
    .filter((index, at, list) => list.indexOf(index) === at);

async function playEffect(part, id) {
  const effect = effectById(id);
  fx.chosen[part] = id;
  const palette = effect.palette ?? [fx.color];
  const indices = targetsOf(part);
  if (!indices.length) {
    // Nothing found: only the drawing shows it.
    const parts = part === "all" ? Object.keys(RGB_PARTS) : [part];
    for (const each of parts) rgb.preview[each] = palette[0];
    renderControl();
    if (rgbDevices().length) toast(t("control.previewOnly"));
    return;
  }
  if (effect.style === "static") {
    for (const index of indices) delete fx.running[index];
    const color = atBrightness(fx.color);
    if (part === "all") await rgbDo("rgb_color", { index: null, color });
    else for (const index of indices) await rgbDo("rgb_color", { index, color });
    return;
  }
  for (const index of indices) fx.running[index] = { style: effect.style, palette };
  await rgbDo("rgb_effect", { indices, style: effect.style, palette, brightness: fx.brightness });
}

/** A new colour recolours the running effect, if it takes one. */
function pickColor(part, color) {
  fx.color = color;
  const effect = effectById(fx.chosen[part] ?? "static");
  playEffect(part, effect.palette ? "static" : effect.id);
}

/** A small strip that moves the way the effect does. */
function effectStrip(style, palette) {
  const colors = style === "rainbow" || style === "cycle" ? RAINBOW : palette;
  return h(
    "span",
    { className: `fx-strip fx-${style}`, "aria-hidden": "true" },
    Array.from({ length: 24 }, (_, at) => {
      const column = at % 12;
      const color = style === "cycle" ? colors[0] : colors[Math.floor((column * colors.length) / 12)];
      // The second colour of a cycling strip comes from the animation.
      return h("i", { style: `--c: ${color}; --i: ${column}; --r: ${(at * 7) % 12}` });
    }),
  );
}

function effectTile(part, { id, name, style, palette }, extra) {
  return h(
    "div",
    { className: "fx-tile" },
    h(
      "button",
      {
        type: "button",
        "aria-pressed": String((fx.chosen[part] ?? "") === id),
        onclick: () => playEffect(part, id),
      },
      effectStrip(style, palette ?? [fx.color]),
      h("b", { dir: "auto" }, name),
    ),
    extra,
  );
}

function effectEditor(part) {
  const name = h("input", { type: "text", maxLength: 24, "aria-label": t("fx.name"), placeholder: t("fx.name") });
  const colors = ["#ff006e", "#7b2cff", "#00d0ff"].map((value, at) =>
    h("input", { type: "color", value, "aria-label": `${t("control.color")} ${at + 1}` }),
  );
  const style = h(
    "select",
    { "aria-label": t("fx.motion") },
    ["flow", "sparkle", "wave", "comet", "breathe"].map((value) => h("option", { value }, t(`fx.motion.${value}`))),
  );
  const save = () => {
    const effect = {
      id: `own-${Date.now()}`,
      name: name.value.trim() || t("fx.mine"),
      style: style.value,
      palette: colors.map((input) => input.value),
    };
    saveOwn([...ownEffects(), effect].slice(-12));
    fx.editing = false;
    playEffect(part, effect.id);
    renderControl();
  };
  return h(
    "div",
    { className: "fx-editor" },
    name,
    colors,
    style,
    h("button", { type: "button", className: "primary", onclick: save }, t("fx.save")),
  );
}

function effectStudio(part) {
  const tile = (id) => effectTile(part, { id, name: t(`fx.${id}`), style: id });
  const matching = SPECIAL_EFFECTS.filter((effect) => fx.group === "all" || effect.groups.includes(fx.group));
  const shownSpecials = fx.more ? matching : matching.slice(0, 9);
  const remove = (id) => {
    saveOwn(ownEffects().filter((effect) => effect.id !== id));
    renderControl();
  };
  const brightness = h("output", { dir: "ltr" }, `${fx.brightness}%`);
  return h(
    "article",
    { className: "rgb-card fx", style: `--light: ${fx.color}` },
    h("h4", {}, t("control.effect")),
    h("div", { className: "fx-grid" }, BASIC_EFFECTS.map(tile)),
    h("h4", {}, t("fx.special")),
    h(
      "div",
      { className: "fx-groups" },
      EFFECT_GROUPS.map((group) =>
        h(
          "button",
          {
            type: "button",
            "aria-pressed": String(group === fx.group),
            onclick: () => {
              fx.group = group;
              renderControl();
            },
          },
          t(`fx.group.${group}`),
        ),
      ),
    ),
    h(
      "div",
      { className: "fx-grid" },
      shownSpecials.map((effect) => effectTile(part, effect)),
      matching.length > 9
        ? h(
            "button",
            {
              type: "button",
              className: "fx-more",
              onclick: () => {
                fx.more = !fx.more;
                renderControl();
              },
            },
            fx.more ? t("fx.less") : h("b", { dir: "ltr" }, `+${matching.length - 9}`),
            fx.more ? null : h("span", {}, t("fx.all")),
          )
        : null,
    ),
    h("h4", {}, t("fx.mineTitle")),
    h(
      "div",
      { className: "fx-grid" },
      ownEffects().map((effect) =>
        effectTile(
          part,
          effect,
          h(
            "button",
            { type: "button", className: "fx-remove", "aria-label": `${t("fx.remove")} – ${effect.name}`, onclick: () => remove(effect.id) },
            "×",
          ),
        ),
      ),
      h(
        "button",
        {
          type: "button",
          className: "fx-more",
          onclick: () => {
            fx.editing = !fx.editing;
            renderControl();
          },
        },
        h("b", {}, "+"),
        h("span", {}, t("fx.new")),
      ),
    ),
    fx.editing ? effectEditor(part) : null,
    row(t("control.color"), swatches(FX_COLORS, fx.color, (color) => pickColor(part, color))),
    row(
      t("control.brightness"),
      h(
        "div",
        { className: "slider" },
        h("input", {
          type: "range",
          min: 5,
          max: 100,
          value: fx.brightness,
          dir: "ltr",
          "aria-label": t("control.brightness"),
          oninput: (e) => (brightness.textContent = `${e.target.value}%`),
          onchange: (e) => {
            fx.brightness = Number(e.target.value);
            // With nothing chosen yet, leave the lights' own colours alone;
            // the next effect or colour picks the brightness up.
            if (fx.chosen[part]) playEffect(part, fx.chosen[part]);
          },
        }),
        brightness,
      ),
    ),
    h(
      "button",
      {
        type: "button",
        onclick: async () => {
          delete fx.chosen[part];
          if (part === "all") await rgbDo("rgb_off", { index: null });
          else for (const index of targetsOf(part)) await rgbDo("rgb_off", { index });
        },
      },
      t(part === "all" ? "control.allOff" : "control.off"),
    ),
    h("p", { className: "hint" }, t("fx.hint")),
  );
}
