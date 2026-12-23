// The Control page: the lights of the PC's parts. Rust talks to OpenRGB
// (rgb.rs); this file draws what it found. Uses `state`, `t`, `call` and
// `invoke` from app.js.

/** The order the parts are listed in; anything else follows. */
const RGB_KINDS = ["motherboard", "cooler", "case", "ram", "gpu", "strip"];

const RGB_PRESETS = ["#ff0000", "#ff6a00", "#ffc400", "#00ff44", "#00d0ff", "#0040ff", "#9b30ff", "#ffffff"];

const rgb = { view: null, seen: "", busy: false, all: "#00d0ff", timer: 0 };

async function loadRgb() {
  clearTimeout(rgb.timer);
  if (state.page !== "control") return;
  const view = await invoke("rgb_view").catch(() => null);
  if (view) rgb.view = view;
  if (state.page !== "control") return;
  // Redrawn only on a change, so an open colour picker stays open.
  if (JSON.stringify([rgb.view, rgb.busy]) !== rgb.seen) renderControl();
  // Look again until there is something to show.
  if (!rgb.view?.devices.length) rgb.timer = setTimeout(loadRgb, 2500);
}

/** Runs a command that changes lights or sets OpenRGB up, then looks again. */
async function rgbDo(command, args, slow) {
  if (slow) {
    rgb.busy = true;
    renderControl();
  }
  try {
    const unable = await call(command, args);
    if (unable > 0) toast(t("control.unable", { count: unable }));
  } catch {
    // Already explained by `call`.
  }
  rgb.busy = false;
  rgb.seen = "";
  await loadRgb();
}

function colorInput(label, value, onpick) {
  return h("input", {
    type: "color",
    value,
    "aria-label": label,
    onchange: (e) => onpick(e.target.value),
  });
}

function colorSwatches(onpick) {
  return h(
    "div",
    { className: "swatches" },
    RGB_PRESETS.map((color) =>
      h("button", {
        type: "button",
        className: "swatch",
        style: `--swatch: ${color}`,
        "aria-label": color,
        onclick: () => onpick(color),
      }),
    ),
  );
}

function deviceCard(device) {
  const index = device.index;
  const mode = device.modes[device.active];
  const set = (change) =>
    rgbDo("rgb_mode", {
      index,
      mode: mode.name,
      color: mode.takes_color ? device.color : null,
      ...change,
    });
  const slider = (key) =>
    mode?.[key] === null || mode?.[key] === undefined
      ? null
      : row(
          t(`control.${key}`),
          h("input", {
            type: "range",
            min: 0,
            max: 100,
            value: mode[key],
            "aria-label": `${t(`control.${key}`)} – ${device.name}`,
            onchange: (e) => set({ [key]: Number(e.target.value) }),
          }),
        );
  // Addressable headers cannot count their own lights.
  const headers = device.zones.map((zone, at) =>
    zone.min === zone.max
      ? null
      : row(
          zone.name,
          h("input", {
            type: "number",
            className: "leds",
            min: zone.min,
            max: zone.max,
            value: zone.leds,
            "aria-label": `${t("control.leds")} – ${zone.name}`,
            onchange: (e) =>
              rgbDo("rgb_resize", { index, zone: at, leds: Math.max(0, Math.round(Number(e.target.value)) || 0) }),
          }),
          t("control.leds"),
        ),
  );
  const color = (value) => rgbDo("rgb_color", { index, color: value });
  return h(
    "article",
    { className: "rgb-card", style: `--light: ${device.color}` },
    h(
      "header",
      {},
      h("span", { className: "rgb-dot" }),
      h(
        "div",
        {},
        h("b", { dir: "auto" }, device.name),
        h("p", {}, [t(`control.kind.${device.kind}`), device.vendor].filter(Boolean).join(" · ")),
      ),
    ),
    row(
      t("control.color"),
      h(
        "div",
        { className: "buttons" },
        colorInput(`${t("control.color")} – ${device.name}`, device.color, color),
        h("button", { type: "button", onclick: () => rgbDo("rgb_off", { index }) }, t("control.off")),
      ),
    ),
    colorSwatches(color),
    device.modes.length > 1
      ? row(
          t("control.effect"),
          h(
            "select",
            {
              "aria-label": `${t("control.effect")} – ${device.name}`,
              onchange: (e) => rgbDo("rgb_mode", { index, mode: e.target.value }),
            },
            device.modes.map((m, at) => h("option", { value: m.name, selected: at === device.active }, m.name)),
          ),
        )
      : null,
    slider("brightness"),
    slider("speed"),
    headers,
  );
}

/** What stands between the user and the lights, if anything. */
function rgbSetup(view) {
  const step = (key, command) =>
    h(
      "div",
      { className: "rgb-setup" },
      h("strong", {}, t(`control.${key}.title`)),
      h("p", {}, t(`control.${key}.text`)),
      h(
        "button",
        { type: "button", className: "primary", disabled: rgb.busy, onclick: () => rgbDo(command, {}, true) },
        rgb.busy ? t("control.wait") : t(`control.${key}.button`),
      ),
    );
  if (view.state === "missing") return step("install", "rgb_install");
  if (view.state === "stopped") return step("start", "rgb_start");
  if (!view.devices.length) return h("p", { className: "rgb-setup" }, t("control.none"));
  return null;
}

function rgbAll(devices) {
  const color = (value) => {
    rgb.all = value;
    rgbDo("rgb_color", { index: null, color: value });
  };
  // Effects any of the parts has, by name.
  const effects = [...new Set(devices.flatMap((d) => d.modes.map((m) => m.name)))];
  return h(
    "article",
    { className: "rgb-card rgb-all", style: `--light: ${rgb.all}` },
    h("header", {}, h("span", { className: "rgb-dot" }), h("div", {}, h("b", {}, t("control.all")))),
    row(
      t("control.color"),
      h(
        "div",
        { className: "buttons" },
        colorInput(t("control.all"), rgb.all, color),
        h("button", { type: "button", onclick: () => rgbDo("rgb_off", { index: null }) }, t("control.allOff")),
      ),
    ),
    colorSwatches(color),
    row(
      t("control.effect"),
      h(
        "select",
        {
          "aria-label": `${t("control.effect")} – ${t("control.all")}`,
          onchange: (e) => e.target.value && rgbDo("rgb_mode", { index: null, mode: e.target.value }),
        },
        h("option", { value: "" }, t("control.choose")),
        effects.map((name) => h("option", { value: name }, name)),
      ),
    ),
  );
}

function renderControl() {
  if (state.page !== "control" || !state.snapshot) return;
  const page = document.getElementById("control");
  const scroll = page.scrollTop;
  const view = rgb.view;
  rgb.seen = JSON.stringify([view, rgb.busy]);
  const rank = (d) => (RGB_KINDS.indexOf(d.kind) + 1 || RGB_KINDS.length + 1);
  const devices = [...(view?.devices ?? [])].sort((a, b) => rank(a) - rank(b));
  const content = [
    h(
      "div",
      { className: "rgb-title" },
      h("h2", {}, t("control.title")),
      h("em", { className: "beta" }, t("control.beta")),
      h(
        "button",
        {
          type: "button",
          onclick: () => {
            rgb.seen = "";
            loadRgb();
          },
        },
        t("control.refresh"),
      ),
    ),
    h("p", { className: "hint" }, t("control.intro")),
    view ? rgbSetup(view) : h("p", { className: "hint" }, t("control.wait")),
    devices.length ? h("div", { className: "rgb-grid" }, rgbAll(devices), devices.map(deviceCard)) : null,
    h(
      "details",
      { className: "rgb-help" },
      h("summary", {}, t("control.help")),
      ["help.case", "help.z5", "help.other", "help.limits"].map((key) => h("p", {}, t(`control.${key}`))),
    ),
  ];
  // Keep the help open across redraws.
  const open = page.querySelector("details")?.open;
  page.replaceChildren(...content.filter(Boolean));
  page.querySelector("details").open = Boolean(open);
  page.scrollTop = scroll;
}
