// The Controllers page, and its tab on the Stats page. Data and the virtual
// controller come from pads.rs. Uses `h`, `segmented` and `row` from common.js,
// `meter` from tools.js, `glyph` from glyphs.js, `state`, `t` and `call` from
// app.js.

const pads = {
  view: null,
  selected: null,
  timer: 0,
  /** Whether the drawing is being kept up to date. */
  live: false,
  seen: "",
  busy: "",
  /** The button being asked for: {index, all, before}. */
  capture: null,
  /** Stick measurements by controller id. */
  measured: {},
};

/** The bits of an input, in the order pads.rs gives them. */
const PAD_BUTTONS = [
  "cross", "circle", "square", "triangle", "l1", "r1", "l2", "r2",
  "share", "options", "l3", "r3", "ps", "touch", "up", "down", "left", "right",
];
/** Those that can be chosen on a controller that only numbers its buttons. */
const MAPPED = PAD_BUTTONS.slice(0, 14);

const straight = (axis) => ({ axis, invert: false });
const PAD_LAYOUTS = {
  // Most cheap USB pads: 1 is triangle, then circle, cross and square.
  usb: { buttons: [2, 1, 3, 0, 4, 5, 6, 7, 8, 9, 10, 11, null, null], sticks: [0, 1, 2, 3].map(straight) },
  // PlayStation order: 1 is square, then cross, circle and triangle.
  ps: { buttons: [1, 2, 0, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13], sticks: [0, 1, 2, 3].map(straight) },
};

const mapKey = (pad) => `pads.map.${pad.vid}:${pad.pid}`;

function mappingOf(pad) {
  if (!pad.needs_mapping) return null;
  try {
    const saved = JSON.parse(localStorage.getItem(mapKey(pad)));
    if (saved?.buttons?.length === MAPPED.length && saved.sticks?.length === 4) return saved;
  } catch {
    // A damaged choice falls back to the common layout.
  }
  return structuredClone(PAD_LAYOUTS.usb);
}

const selectedPad = () =>
  pads.view?.pads.find((pad) => pad.id === pads.selected) ?? pads.view?.pads[0] ?? null;

async function fetchPads() {
  pads.view = await invoke("pads_view").catch(() => pads.view);
  const pad = selectedPad();
  if (pad?.id !== pads.selected) pads.capture = null;
  pads.selected = pad?.id ?? null;
}

async function loadPads() {
  clearTimeout(pads.timer);
  if (state.page !== "pads") return;
  await fetchPads();
  if (state.page !== "pads") return;
  renderPads();
  watchPad();
  clearTimeout(pads.timer);
  pads.timer = setTimeout(loadPads, 2500);
}

/** Keeps the drawing following the controller while the page is shown. */
async function watchPad() {
  if (pads.live) return;
  pads.live = true;
  while (state.page === "pads" && selectedPad() && !document.hidden) {
    const pad = selectedPad();
    let wait = 30;
    try {
      const input = await invoke("pads_input", { id: pad.id, mapping: mappingOf(pad) });
      if (input && pad.id === selectedPad()?.id) {
        draw(input);
        captureButton(pad, input);
      }
    } catch {
      // Unplugged, or held by another program.
      wait = 1000;
    }
    await new Promise((done) => setTimeout(done, wait));
  }
  pads.live = false;
}

function draw(input) {
  const drawing = document.querySelector("#pads .pad-drawing");
  if (!drawing) return;
  for (const part of drawing.querySelectorAll("[data-b]")) {
    part.classList.toggle("on", Boolean(input.buttons & (1 << PAD_BUTTONS.indexOf(part.dataset.b))));
  }
  for (const [side, x, y] of [["l", input.lx, input.ly], ["r", input.rx, input.ry]]) {
    drawing.querySelector(`[data-stick="${side}"]`).setAttribute("transform", `translate(${x * 14} ${y * 14})`);
    drawing.querySelector(`[data-axis="${side}"]`).textContent = `${side.toUpperCase()}  ${x.toFixed(2)}  ${y.toFixed(2)}`;
  }
  for (const [side, value] of [["l", input.lt], ["r", input.rt]]) {
    drawing.querySelector(`[data-pull="${side}"]`).setAttribute("width", String(64 * value));
  }
}

// ---------- the drawing ----------

function shape(tag, attributes, ...children) {
  const element = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
  element.append(...children);
  return element;
}

function padDrawing(kind) {
  const xbox = kind === "xbox";
  const sony = !xbox;
  const [leftStick, cross, rightStick, face] = xbox
    ? [[108, 104], [156, 166], [252, 166], [300, 104]]
    : [[152, 168], [100, 106], [248, 168], [300, 106]];
  const button = (name, x, y, r, label) => [
    shape("circle", { cx: x, cy: y, r, "data-b": name, class: "key" }),
    label ? shape("text", { x, y: y + 4, class: `label ${name}` }, label) : "",
  ];
  const bar = (name, x, y, width, label) => [
    shape("rect", { x, y, width, height: 14, rx: 7, "data-b": name, class: "key" }),
    shape("text", { x: x + width / 2, y: y + 11, class: "label" }, label),
  ];
  const arm = (name, dx, dy) =>
    shape("rect", {
      x: cross[0] + dx * 17 - 9, y: cross[1] + dy * 17 - 9, width: 18, height: 18, rx: 4,
      "data-b": name, class: "key",
    });
  const stick = (side, press, [x, y]) => [
    shape("circle", { cx: x, cy: y, r: 30, class: "well" }),
    shape("g", { "data-stick": side }, shape("circle", { cx: x, cy: y, r: 20, "data-b": press, class: "key" })),
  ];
  const marks = xbox ? ["A", "B", "X", "Y"] : ["✕", "○", "□", "△"];
  const trigger = (side, name, x, label) => [
    shape("rect", { x, y: 8, width: 64, height: 16, rx: 6, "data-b": name, class: "key" }),
    shape("rect", { x, y: 8, width: 0, height: 16, rx: 6, "data-pull": side, class: "pull" }),
    shape("text", { x: x + 32, y: 20, class: "label" }, label),
  ];
  const svg = shape(
    "svg",
    { viewBox: "0 0 400 290", class: "pad-drawing", "data-kind": kind, role: "img", "aria-label": t("pads.drawing") },
    ...[
      trigger("l", "l2", 70, xbox ? "LT" : "L2"),
      trigger("r", "r2", 266, xbox ? "RT" : "R2"),
      bar("l1", 68, 30, 68, xbox ? "LB" : "L1"),
      bar("r1", 264, 30, 68, xbox ? "RB" : "R1"),
      shape("path", {
        class: "body",
        d: "M92 52 H308 C346 56 362 92 376 160 C392 236 376 272 350 270 C322 268 306 222 272 212 H128 C94 222 78 268 50 270 C24 272 8 236 24 160 C38 92 54 56 92 52 Z",
      }),
      sony ? shape("rect", { x: 148, y: 60, width: 104, height: 58, rx: 10, "data-b": "touch", class: "key pad-touch" }) : [],
      button("share", sony ? 134 : 176, sony ? 72 : 104, 7),
      button("options", sony ? 266 : 224, sony ? 72 : 104, 7),
      sony ? button("ps", 200, 150, 11, "PS") : button("ps", 200, 72, 15, "⊗"),
      arm("up", 0, -1),
      arm("down", 0, 1),
      arm("left", -1, 0),
      arm("right", 1, 0),
      button("cross", face[0], face[1] + 24, 12, marks[0]),
      button("circle", face[0] + 24, face[1], 12, marks[1]),
      button("square", face[0] - 24, face[1], 12, marks[2]),
      button("triangle", face[0], face[1] - 24, 12, marks[3]),
      stick("l", "l3", leftStick),
      stick("r", "r3", rightStick),
      shape("text", { x: 118, y: 286, class: "readout", "data-axis": "l" }, "L"),
      shape("text", { x: 282, y: 286, class: "readout", "data-axis": "r" }, "R"),
    ].flat(Infinity).filter(Boolean),
  );
  return h("div", { className: "pad-stage", dir: "ltr" }, svg);
}

// ---------- the page ----------

const MARKS = { genuine: "✓", clone: "✕", brand: "★", generic: "!", unknown: "?" };

function verdictBadge(pad) {
  return h(
    "span",
    { className: "verdict", "data-level": pad.verdict.level },
    h("b", {}, MARKS[pad.verdict.level]),
    t(`pads.level.${pad.verdict.level}`),
  );
}

function padFacts(pad) {
  const hex = (n) => n.toString(16).padStart(4, "0").toUpperCase();
  const lines = [
    [t("pads.maker"), pad.maker ?? t("pads.unknown")],
    [t("pads.connection"), t(`pads.via.${pad.connection}`)],
    pad.vid === null ? null : ["VID:PID", h("bdi", { dir: "ltr" }, `${hex(pad.vid)}:${hex(pad.pid)}`)],
    pad.verdict.built ? [t("pads.firmware"), h("bdi", { dir: "ltr" }, pad.verdict.built)] : null,
    pad.battery === null ? null : [t("pads.battery"), h("bdi", { dir: "ltr" }, `${pad.battery}%`)],
  ];
  return h(
    "dl",
    { className: "pad-facts" },
    lines.filter(Boolean).map(([name, value]) => h("div", {}, h("dt", {}, name), h("dd", {}, value))),
  );
}

async function padDo(name, work) {
  if (pads.busy) return;
  pads.busy = name;
  redrawPads();
  try {
    await work();
  } catch {
    // Already explained by `call`.
  }
  pads.busy = "";
  await fetchPads();
  redrawPads();
  const remap = pads.remap;
  pads.remap = null;
  // Not after "stop": that controller is no longer being stood in for.
  if (remap && pads.view?.pads.some((pad) => pad.id === remap.id && pad.emulating)) {
    emulate(remap, pads.view.pads.find((pad) => pad.id === remap.id).emulating);
  }
}

function redrawPads() {
  renderPads();
  renderStats();
}

const deadKey = (pad) => `pads.dead.${pad.vid}:${pad.pid}`;
const deadzoneOf = (pad) => Math.min(40, Math.max(0, Number(localStorage.getItem(deadKey(pad))) || 0));

const emulate = (pad, target) =>
  padDo("emulate", () =>
    call("pads_emulate", { id: pad.id, target, mapping: mappingOf(pad), deadzone: deadzoneOf(pad) }),
  );

/** Trying the motors, the light bar, and how much of each stick to ignore. */
function feelCard(pad) {
  const sony = pad.kind === "dualsense" || pad.kind === "dualshock4";
  const motors = sony || pad.kind === "xbox";
  const busy = pads.busy !== "";
  const light = (value) => {
    const color = [1, 3, 5].map((at) => parseInt(value.slice(at, at + 2), 16));
    call("pads_light", { id: pad.id, color }).catch(() => {});
  };
  return h(
    "section",
    { className: "tool-card" },
    h("h3", {}, t("pads.feelTitle")),
    motors
      ? h(
          "button",
          { type: "button", disabled: busy, onclick: () => padDo("rumble", () => call("pads_rumble", { id: pad.id })) },
          t("pads.rumble"),
        )
      : null,
    sony
      ? row(
          t("pads.light"),
          h("input", {
            type: "color",
            value: "#0040ff",
            "aria-label": t("pads.light"),
            onchange: (e) => light(e.target.value),
          }),
        )
      : null,
    pad.targets.length
      ? row(
          t("pads.deadzone"),
          select(
            [0, 5, 8, 10, 15, 20, 25, 30].map((v) => [String(v), `${v}%`]),
            String(deadzoneOf(pad)),
            (value) => {
              localStorage.setItem(deadKey(pad), value);
              if (pad.emulating) emulate(pad, pad.emulating);
            },
          ),
          t("pads.deadzoneHint"),
        )
      : null,
  );
}

function virtualCard(pad) {
  const busy = pads.busy !== "";
  if (!pads.view.driver) {
    return h(
      "section",
      { className: "tool-card" },
      h("h3", {}, t("pads.virtualTitle")),
      h("p", {}, t("pads.driverText")),
      h(
        "button",
        {
          type: "button",
          className: "primary",
          disabled: busy,
          onclick: () => padDo("driver", () => call("pads_driver")),
        },
        t(pads.busy === "driver" ? "pads.installing" : "pads.install"),
      ),
    );
  }
  if (!pad.targets.length) {
    return h("section", { className: "tool-card" }, h("h3", {}, t("pads.virtualTitle")), h("p", {}, t("pads.noTargets")));
  }
  return h(
    "section",
    { className: "tool-card" },
    h("h3", {}, t("pads.virtualTitle")),
    h("p", {}, t("pads.virtualText")),
    pad.emulating
      ? h("p", { className: "ok", role: "status" }, t("pads.active", { target: t(`pads.target.${pad.emulating}`) }))
      : null,
    h(
      "div",
      { className: "buttons" },
      pad.targets.map((target) =>
        h(
          "button",
          {
            type: "button",
            className: pad.emulating === target ? "primary" : "",
            "aria-pressed": String(pad.emulating === target),
            disabled: busy,
            onclick: () => emulate(pad, target),
          },
          t(`pads.as.${target}`),
        ),
      ),
      pad.emulating
        ? h(
            "button",
            { type: "button", disabled: busy, onclick: () => padDo("stop", () => call("pads_stop", { id: pad.id })) },
            t("pads.stop"),
          )
        : null,
    ),
    h("p", { className: "hint" }, t("pads.virtualHint")),
  );
}

function saveMapping(pad, mapping) {
  localStorage.setItem(mapKey(pad), JSON.stringify(mapping));
  redrawPads();
  // A running virtual controller takes the new choice; if something else is
  // being done right now, as soon as that is over.
  if (!pad.emulating) return;
  if (pads.busy) pads.remap = pad;
  else emulate(pad, pad.emulating);
}

/** Takes the next button pressed for the one being asked for. */
function captureButton(pad, input) {
  const capture = pads.capture;
  if (!capture || input.raw === null) return;
  // Buttons already held when the question appeared do not count.
  capture.before = capture.before === null ? input.raw : capture.before & input.raw;
  const fresh = input.raw & ~capture.before;
  if (!fresh) return;
  const mapping = mappingOf(pad);
  const number = 31 - Math.clz32(fresh & -fresh);
  mapping.buttons = mapping.buttons.map((other) => (other === number ? null : other));
  mapping.buttons[capture.index] = number;
  const next = capture.index + 1;
  pads.capture = capture.all && next < MAPPED.length ? { index: next, all: true, before: input.raw } : null;
  saveMapping(pad, mapping);
}

function ask(index, all) {
  pads.capture = { index, all, before: null };
  redrawPads();
}

function mappingCard(pad) {
  const mapping = mappingOf(pad);
  const capture = pads.capture;
  const axes = ["X", "Y", "Z", "R", "U", "V"];
  return h(
    "section",
    { className: "tool-card" },
    h("h3", {}, t("pads.mapTitle")),
    h("p", {}, t("pads.mapText")),
    capture
      ? h(
          "div",
          { className: "pad-ask", role: "status" },
          h("b", {}, t("pads.press", { button: t(`pads.button.${MAPPED[capture.index]}`) })),
          capture.all && capture.index + 1 < MAPPED.length
            ? h("button", { type: "button", onclick: () => ask(capture.index + 1, true) }, t("pads.skip"))
            : null,
          h(
            "button",
            {
              type: "button",
              onclick: () => {
                pads.capture = null;
                redrawPads();
              },
            },
            t("pads.done"),
          ),
        )
      : h(
          "div",
          { className: "buttons" },
          h("button", { type: "button", className: "primary", onclick: () => ask(0, true) }, t("pads.mapAll")),
          h("button", { type: "button", onclick: () => saveMapping(pad, structuredClone(PAD_LAYOUTS.usb)) }, t("pads.presetUsb")),
          h("button", { type: "button", onclick: () => saveMapping(pad, structuredClone(PAD_LAYOUTS.ps)) }, t("pads.presetPs")),
        ),
    h(
      "div",
      { className: "pad-map" },
      MAPPED.map((name, index) =>
        h(
          "button",
          { type: "button", "aria-pressed": String(capture?.index === index), onclick: () => ask(index, false) },
          h("span", {}, t(`pads.button.${name}`)),
          h("b", { dir: "ltr" }, mapping.buttons[index] === null ? "—" : String(mapping.buttons[index] + 1)),
        ),
      ),
    ),
    h(
      "div",
      { className: "pad-sticks" },
      mapping.sticks.map((chosen, at) => {
        const change = (value) => {
          mapping.sticks[at] = { ...chosen, ...value };
          saveMapping(pad, mapping);
        };
        const select = h(
          "select",
          { onchange: (e) => change({ axis: Number(e.target.value) }) },
          axes.map((axis, number) => h("option", { value: String(number) }, axis)),
        );
        select.value = String(chosen.axis);
        select.setAttribute("aria-label", t(`pads.stick.${at}`));
        return h(
          "div",
          {},
          h("span", {}, t(`pads.stick.${at}`)),
          select,
          h(
            "label",
            {},
            h("input", { type: "checkbox", checked: chosen.invert, onchange: (e) => change({ invert: e.target.checked }) }),
            t("pads.invert"),
          ),
        );
      }),
    ),
  );
}

function renderPads() {
  if (state.page !== "pads" || !state.snapshot) return;
  const page = document.getElementById("pads");
  // Redrawn only on a change, so lists stay open and the drawing keeps still.
  const pad = selectedPad();
  const seen = JSON.stringify([
    state.snapshot.preferences.language, pads.view, pads.selected, pads.busy, pads.capture?.index,
    pad && mappingOf(pad),
  ]);
  if (seen === pads.seen && page.firstChild) return;
  pads.seen = seen;
  const focused = [...page.querySelectorAll("button, select, input")].indexOf(document.activeElement);
  const scroll = page.scrollTop;
  const list = pads.view?.pads ?? [];
  const content = [h("h2", {}, t("nav.pads")), h("p", { className: "hint" }, t("pads.intro"))];
  if (!pad) {
    content.push(
      h(
        "section",
        { className: "tool-card pad-empty" },
        padDrawing("dualsense"),
        h("h3", {}, t(pads.view ? "pads.none" : "pads.looking")),
        h("p", {}, t("pads.noneText")),
      ),
    );
  } else {
    if (list.length > 1) {
      content.push(
        segmented(
          list.map((item) => [item.id, item.name]),
          pad.id,
          (id) => {
            pads.selected = id;
            pads.capture = null;
            renderPads();
          },
        ),
      );
    }
    content.push(
      h(
        "section",
        { className: "tool-card pad-hero" },
        h("header", {}, h("h3", {}, pad.name), verdictBadge(pad)),
        h(
          "div",
          { className: "pad-split" },
          padDrawing(pad.kind),
          h("div", {}, padFacts(pad), h("p", { className: "hint" }, t(`pads.reason.${pad.verdict.reason}`))),
        ),
      ),
      feelCard(pad),
      virtualCard(pad),
      pad.needs_mapping && pad.targets.length ? mappingCard(pad) : null,
    );
  }
  page.replaceChildren(...content.filter(Boolean));
  if (focused >= 0) page.querySelectorAll("button, select, input")[focused]?.focus({ preventScroll: true });
  page.scrollTop = scroll;
}

// ---------- the Stats tab ----------

function measure(pad) {
  return padDo("measure", async () => {
    pads.measured[pad.id] = await call("pads_measure", { id: pad.id, mapping: mappingOf(pad) });
  });
}

/** A stick resting further out than this is drifting. */
const DRIFT = 8;

function padStats() {
  const list = pads.view?.pads ?? [];
  if (!list.length) {
    return h(
      "section",
      { className: "tool-card" },
      h("h3", {}, glyph("pads"), t(pads.view ? "pads.none" : "pads.looking")),
      h("p", {}, t("pads.noneText")),
    );
  }
  const count = (level) => list.filter((pad) => pad.verdict.level === level).length;
  return [
    h(
      "div",
      { className: "pad-totals" },
      [
        [t("pads.total"), list.length],
        [t("pads.level.genuine"), count("genuine")],
        [t("pads.level.clone"), count("clone")],
        [t("pads.virtualCount"), list.filter((pad) => pad.emulating).length],
      ].map(([name, value]) => h("div", { className: "tool-card" }, h("b", {}, String(value)), h("span", {}, name))),
    ),
    h(
      "div",
      { className: "stat-grid" },
      list.map((pad) => {
        const result = pads.measured[pad.id];
        return h(
          "section",
          { className: "tool-card" },
          h("h3", {}, glyph("pads"), pad.name),
          verdictBadge(pad),
          padFacts(pad),
          pad.battery === null ? null : meter(pad.battery / 100, 2),
          pad.emulating ? h("p", { className: "ok" }, t("pads.active", { target: t(`pads.target.${pad.emulating}`) })) : null,
          result
            ? [
                result.rate === null
                  ? null
                  : h("p", {}, t("pads.rate", { rate: result.rate })),
                [["pads.driftLeft", result.left], ["pads.driftRight", result.right]].map(([key, value]) =>
                  h(
                    "div",
                    { className: "pad-drift" },
                    h("span", {}, t(key, { value })),
                    meter(value / 30, DRIFT / 30),
                  ),
                ),
                h("p", { className: "hint" }, t(Math.max(result.left, result.right) >= DRIFT ? "pads.drifting" : "pads.steady")),
              ]
            : h("p", { className: "hint" }, t("pads.measureHint")),
          h(
            "button",
            { type: "button", disabled: pads.busy !== "", onclick: () => measure(pad) },
            t(pads.busy === "measure" ? "pads.measuring" : "pads.measure"),
          ),
        );
      }),
    ),
  ];
}

document.addEventListener("visibilitychange", () => {
  if (!document.hidden) loadPads();
});
