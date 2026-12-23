// The Control page: the lights of the PC's parts, with a drawing of the case
// as a live preview. Rust talks to OpenRGB (rgb.rs); this file draws what it
// found. Uses `state`, `t`, `call`, `invoke` and `toast` from app.js.

/** The sections, in order, and the OpenRGB device types each one holds. */
const RGB_PARTS = {
  all: [],
  case: ["case", "strip", "light"],
  cpu: ["cooler"],
  ram: ["ram"],
  gpu: ["gpu"],
  board: ["motherboard"],
  other: [],
};

const rgb = {
  view: null,
  seen: "",
  busy: false,
  timer: 0,
  part: "all",
  profiles: null,
  /** Colours tried on parts that were not found: shown in the drawing only. */
  preview: {},
};

async function loadRgb() {
  clearTimeout(rgb.timer);
  if (state.page !== "control") return;
  const view = await invoke("rgb_view").catch(() => null);
  if (view) rgb.view = view;
  rgb.profiles = (await invoke("rgb_profiles").catch(() => null)) ?? rgb.profiles;
  if (state.page !== "control") return;
  // As an administrator nothing has to be asked, so the lights just start.
  if (view?.state === "stopped" && state.snapshot?.elevated && !rgb.busy && !rgb.started) {
    rgb.started = true;
    rgbDo("rgb_start");
    return;
  }
  // Redrawn only on a change, so an open colour picker stays open.
  if (JSON.stringify([rgb.view, rgb.busy, rgb.profiles]) !== rgb.seen) renderControl();
  // Look again until there is something to show.
  if (!rgb.view?.devices.length) rgb.timer = setTimeout(loadRgb, 2500);
}

/** The commands after which the backend no longer animates the device. */
const RGB_TAKEOVER = ["rgb_off", "rgb_mode", "rgb_revive", "rgb_color", "rgb_zone", "rgb_resize", "rgb_restart", "rgb_profile_apply"];

/** Runs a command that changes lights or sets OpenRGB up, then looks again. */
async function rgbDo(command, args, slow) {
  // These take over from whatever was animating.
  if (RGB_TAKEOVER.includes(command)) {
    // Without an index (all of them, or a restart) every animation ends.
    for (const index of Object.keys(fx.running)) {
      if ((args.index ?? null) === null || args.index === Number(index)) delete fx.running[index];
    }
  }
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

// ---------- which hardware belongs to which part ----------

const rgbDevices = () => rgb.view?.devices ?? [];

const partOfKind = (kind) =>
  Object.keys(RGB_PARTS).find((part) => RGB_PARTS[part].includes(kind)) ?? "other";

const devicesOf = (part) => rgbDevices().filter((device) => partOfKind(device.kind) === part);

/**
 * The motherboard's addressable headers, where case fans are plugged in. One
 * whose lights OpenRGB counted itself has a fixed number of them, so besides
 * the resizable zones, any chain of lights that is not part of the board counts.
 */
const rgbHeaders = () =>
  devicesOf("board").flatMap((device) =>
    device.zones
      .map((zone, at) => ({ device, zone, at }))
      .filter(
        ({ zone }) =>
          zone.min !== zone.max || (zone.leds > 1 && !/mainboard|onboard|chipset|logo|i\/?o|pch/i.test(zone.name)),
      ),
  );

const countOf = (part) => {
  if (part === "all") return rgbDevices().length;
  return devicesOf(part).length + (part === "case" ? rgbHeaders().length : 0);
};

/** A part that was not found is left out, once anything at all was found. */
const shown = (part) =>
  part === "all" || countOf(part) > 0 || (part !== "other" && !rgbDevices().length);

/** How the drawing should light one part. */
function lightOf(part, at = 0) {
  const headers = part === "case" ? rgbHeaders().filter(({ zone }) => zone.leds > 0) : [];
  const own = devicesOf(part);
  const header = headers[at % (headers.length || 1)];
  const device = header?.device ?? own[at % (own.length || 1)];
  if (!device) {
    const color = rgb.preview[part];
    return { color, on: Boolean(color) && color !== "#000000" };
  }
  const running = fx.running[device.index];
  if (running) {
    const rainbow = running.style === "rainbow" || running.style === "cycle";
    return { color: rainbow ? "#ff2a55" : running.palette[0], on: true, effect: rainbow ? "rainbow" : "pulse" };
  }
  const color = header?.zone.color ?? device.color;
  const mode = device.modes[device.active]?.name ?? "";
  if (/^off$/i.test(mode)) return { color, on: false };
  if (/rainbow|spectrum|cycle|wave/i.test(mode)) return { color: "#ff2a55", on: true, effect: "rainbow" };
  if (/breath|flash|strob|puls/i.test(mode)) return { color, on: true, effect: "pulse" };
  return { color, on: color !== "#000000" };
}

// ---------- the drawing ----------

function fanArt(x, y, r) {
  const blade = `M0 0 C ${r * 0.1} ${-r * 0.5}, ${r * 0.55} ${-r * 0.72}, ${r * 0.74} ${-r * 0.36} C ${r * 0.5} ${-r * 0.22}, ${r * 0.28} ${-r * 0.1}, 0 0 Z`;
  return `<g transform="translate(${x} ${y})">
    <rect class="frame" x="${-r - 6}" y="${-r - 6}" width="${2 * r + 12}" height="${2 * r + 12}" rx="14"/>
    <circle class="hole" r="${r}"/>
    <circle class="glow" r="${r * 0.9}"/>
    <g class="blades">${[0, 1, 2, 3, 4, 5, 6].map((i) => `<path d="${blade}" transform="rotate(${(i * 360) / 7})"/>`).join("")}</g>
    <circle class="hub" r="${r * 0.24}"/>
    <circle class="lit" r="${r * 0.1}"/>
  </g>`;
}

function tagArt(x, y, text) {
  const width = Math.max(58, text.length * 8 + 24);
  return `<g class="tag" transform="translate(${x} ${y})">
    <rect x="${-width / 2}" y="-12" width="${width}" height="24" rx="12"/>
    <text y="4.5">${text}</text>
  </g>`;
}

function ramArt() {
  return [0, 1, 2, 3]
    .map((i) => {
      const x = 356 + i * 23;
      return `<g class="stick" data-stick="${i}">
        <rect class="body" x="${x}" y="62" width="15" height="166" rx="3"/>
        <rect class="lit" x="${x + 3}" y="66" width="9" height="158" rx="3"/>
      </g>`;
    })
    .join("");
}

function caseSvg() {
  const name = (part) => t(`control.part.${part}`);
  const part = (id, body) =>
    `<g class="part" data-part="${id}" role="button" tabindex="0" aria-label="${name(id)} – ${t("control.preview")}">${body}</g>`;
  const lines = (x, y, count, step, length) =>
    Array.from({ length: count }, (_, i) => `M${x + i * step} ${y}v${length}`).join("");
  return `<svg viewBox="0 0 720 530" xmlns="http://www.w3.org/2000/svg">
    <rect class="foot" x="60" y="508" width="70" height="14" rx="5"/>
    <rect class="foot" x="590" y="508" width="70" height="14" rx="5"/>
    <rect class="shell" x="6" y="6" width="708" height="506" rx="24"/>
    <rect class="inside" x="18" y="18" width="684" height="482" rx="16"/>
    <path class="vent" d="${lines(230, 22, 26, 11, 9)}"/>

    ${part(
      "board",
      `<rect class="pcb outline" x="140" y="38" width="344" height="344" rx="10"/>
      <path class="trace" d="M200 230h60l18 18h90M205 80h26l12-12h80M160 345h120l20-20h60M455 250v60l-20 20"/>
      <rect class="metal" x="150" y="50" width="46" height="170" rx="8"/>
      <rect class="lit" x="180" y="62" width="6" height="146" rx="3"/>
      <rect class="metal" x="392" y="336" width="78" height="36" rx="7"/>
      <rect class="lit" x="400" y="360" width="62" height="5" rx="2.5"/>
      <rect class="lit" x="472" y="56" width="5" height="190" rx="2.5"/>
      ${tagArt(270, 360, name("board"))}`,
    )}

    ${part(
      "cpu",
      `<rect class="metal outline" x="202" y="62" width="136" height="136" rx="18"/>
      <path class="fins" d="${lines(210, 68, 13, 10, 124)}"/>
      ${fanArt(270, 130, 54)}
      ${tagArt(270, 216, name("cpu"))}`,
    )}

    ${part(
      "ram",
      `<rect class="outline" x="350" y="54" width="96" height="182" rx="8"/>
      ${ramArt()}
      ${tagArt(398, 254, name("ram"))}`,
    )}

    ${part(
      "gpu",
      `<rect class="metal outline" x="150" y="272" width="330" height="58" rx="10"/>
      <path class="fins" d="${lines(170, 312, 30, 10, 12)}"/>
      <rect class="lit" x="166" y="282" width="298" height="6" rx="3"/>
      ${tagArt(315, 304, name("gpu"))}`,
    )}

    ${part(
      "case",
      `<rect class="outline area" x="24" y="78" width="100" height="112" rx="14"/>
      <rect class="outline area" x="544" y="30" width="148" height="390" rx="16"/>
      ${fanArt(74, 134, 42)}
      ${fanArt(618, 96, 56)}
      ${fanArt(618, 225, 56)}
      ${fanArt(618, 354, 56)}
      <rect class="lit" x="40" y="410" width="484" height="5" rx="2.5"/>
      ${tagArt(618, 446, name("case"))}`,
    )}

    <path class="shroud" d="M18 420h506l26 -0 0 80H34a16 16 0 0 1-16-16Z"/>
    <path class="vent" d="${lines(60, 444, 18, 10, 32)}"/>
    <text class="brand-art" x="380" y="467">TABESH</text>
    <path class="glass" d="M18 34a16 16 0 0 1 16-16h250L90 500H34a16 16 0 0 1-16-16Z"/>
  </svg>`;
}

function rgbPreview() {
  const stage = h("figure", { className: "rgb-case" });
  // Fixed markup and our own translations: nothing from outside goes in here.
  stage.innerHTML = caseSvg();
  const paint = (element, light) => {
    element.classList.toggle("on", light.on);
    element.classList.toggle("fx-rainbow", light.effect === "rainbow");
    element.classList.toggle("fx-pulse", light.effect === "pulse");
    if (light.color) element.style.setProperty("--light", light.color);
  };
  for (const part of stage.querySelectorAll(".part")) {
    const id = part.dataset.part;
    if (!shown(id)) {
      part.remove();
      continue;
    }
    if (id === "ram") {
      part.querySelectorAll(".stick").forEach((stick, at) => paint(stick, lightOf("ram", at)));
    } else {
      paint(part, lightOf(id));
    }
    part.classList.toggle("selected", rgb.part === id);
    part.addEventListener("click", () => pickPart(id));
    part.addEventListener("keydown", (event) => {
      if (event.key !== "Enter" && event.key !== " ") return;
      event.preventDefault();
      pickPart(id);
    });
  }
  stage.append(h("figcaption", {}, t("control.previewHint")));
  return stage;
}

// ---------- the settings ----------

function pickPart(part) {
  rgb.part = part;
  renderControl();
}

function colorInput(label, value, onpick) {
  return h("input", {
    type: "color",
    value,
    "aria-label": label,
    onchange: (e) => onpick(e.target.value),
  });
}

/** One light's card: a name, a colour, and whatever else it can do. */
function lightCard({ name, note, light, offLabel, onColor, onOff }, ...more) {
  return h(
    "article",
    { className: "rgb-card", style: `--light: ${light}` },
    h(
      "header",
      {},
      h("span", { className: "rgb-dot" }),
      h("div", {}, h("b", { dir: "auto" }, name), note ? h("p", {}, note) : null),
    ),
    row(
      t("control.color"),
      h(
        "div",
        { className: "buttons" },
        colorInput(`${t("control.color")} – ${name}`, light, onColor),
        h("button", { type: "button", onclick: onOff }, offLabel ?? t("control.off")),
      ),
    ),
    ...more,
  );
}

function deviceCard(device, title, about) {
  // Its light-by-light mode leaves a steady board dark, so it is not offered.
  const offered = device.modes
    .map((m, at) => ({ m, at }))
    .filter(({ m, at }) => !device.steady || at === device.active || !/^direct$/i.test(m.name));
  const index = device.index;
  const mode = device.modes[device.active];
  const set = (change) =>
    rgbDo("rgb_mode", {
      index,
      mode: mode.name,
      // Without a colour the lights keep theirs: headers may each have one.
      color: null,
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
            "aria-label": `${t(`control.${key}`)} – ${title ?? device.name}`,
            onchange: (e) => set({ [key]: Number(e.target.value) }),
          }),
        );
  return lightCard(
    {
      name: title ?? device.name,
      note: about ?? [t(`control.kind.${device.kind}`), device.vendor].filter(Boolean).join(" · "),
      light: device.color,
      onColor: (color) => rgbDo("rgb_color", { index, color }),
      onOff: () => rgbDo("rgb_off", { index }),
    },
    device.modes.length > 1
      ? row(
          t("control.effect"),
          h(
            "select",
            {
              "aria-label": `${t("control.effect")} – ${title ?? device.name}`,
              onchange: (e) => rgbDo("rgb_mode", { index, mode: e.target.value }),
            },
            offered.map(({ m, at }) => h("option", { value: m.name, selected: at === device.active }, m.name)),
          ),
        )
      : null,
    slider("brightness"),
    slider("speed"),
  );
}

/** Lights everything (or one device) up again, whatever state it was in. */
function reviveButton(index) {
  return h(
    "button",
    {
      type: "button",
      className: "rgb-revive",
      "aria-label": t("control.revive"),
      onclick: () => rgbDo("rgb_revive", { index }),
    },
    `💡 ${t("control.revive")}`,
  );
}

/** The motherboard's ARGB headers: one colour for all, then each by itself. */
function headerCards(headers) {
  const color = async (list, value) => {
    for (const { device, at } of list) await rgbDo("rgb_zone", { index: device.index, zone: at, color: value });
  };
  const line = (header) => {
    const { device, zone, at } = header;
    const light = zone.color ?? "#000000";
    return h(
      "div",
      { className: "rgb-header", style: `--light: ${light}` },
      h("span", { className: "rgb-dot" }),
      h("b", { dir: "auto", title: device.name }, zone.name),
      colorInput(`${t("control.color")} – ${zone.name}`, light, (value) => color([header], value)),
      h(
        "label",
        {},
        h("input", {
          type: "number",
          className: "leds",
          min: zone.min,
          max: zone.max,
          value: zone.leds,
          "aria-label": `${t("control.leds")} – ${zone.name}`,
          disabled: zone.min === zone.max,
          onchange: (e) =>
            rgbDo("rgb_resize", {
              index: device.index,
              zone: at,
              leds: Math.max(0, Math.round(Number(e.target.value)) || 0),
            }),
        }),
        "LED",
      ),
      h("button", { type: "button", onclick: () => color([header], "#000000") }, t("control.off")),
    );
  };
  return [
    lightCard({
      name: t("control.allFans"),
      light: headers[0].zone.color ?? "#000000",
      onColor: (value) => color(headers, value),
      onOff: () => color(headers, "#000000"),
    }),
    h(
      "article",
      { className: "rgb-headers" },
      h("h4", {}, t("control.headers")),
      h("p", { className: "hint" }, t("control.headersHint")),
      headers.map(line),
    ),
  ];
}

function foundList(devices) {
  return h(
    "div",
    { className: "rgb-found" },
    devices.map((device) =>
      h(
        "button",
        {
          type: "button",
          style: `--light: ${device.color}`,
          "aria-label": device.name,
          onclick: () => pickPart(partOfKind(device.kind)),
        },
        h("span", { className: "rgb-dot" }),
        h("b", { dir: "auto" }, device.name),
        h("small", {}, t(`control.part.${partOfKind(device.kind)}`)),
      ),
    ),
  );
}

/** What is in the way of finding everything, and what to do about it. */
function rgbDoctor(view) {
  if (view?.state !== "ready") return null;
  const note = (text, ...actions) =>
    h("div", { className: "rgb-setup" }, h("p", {}, text), ...actions);
  const action = (key, run, className = "") =>
    h("button", { type: "button", className, disabled: rgb.busy, onclick: run }, rgb.busy ? t("control.wait") : t(key));
  return [
    view.others.length ? note(t("control.others", { names: view.others.join(t("list.separator")) })) : null,
    view.outdated
      ? note(t("control.outdated"), action("control.update", () => rgbDo("rgb_restart", { update: true }, true), "primary"))
      : null,
    view.devices.some((device) => device.kind === "motherboard") ? null : note(t("control.noBoard")),
    h(
      "div",
      { className: "rgb-tools" },
      action("control.rescan", () => rgbDo("rgb_restart", { update: false }, true)),
      action("control.report", copyReport),
    ),
    rgb.report
      ? h("textarea", { className: "rgb-report", readOnly: true, dir: "ltr", rows: 10, value: rgb.report, "aria-label": t("control.report") })
      : null,
  ];
}

/** Copies the report, and shows it in case the clipboard refuses. */
async function copyReport() {
  try {
    rgb.report = await call("rgb_report");
  } catch {
    return; // Already explained by `call`.
  }
  renderControl();
  await navigator.clipboard.writeText(rgb.report).then(
    () => toast(t("control.copied")),
    () => {},
  );
}

/** The effects, and under them what is particular to each device. */
function partCards(part) {
  const devices = rgbDevices();
  const headers = part === "case" ? rgbHeaders() : [];
  const own = part === "all" ? devices : devicesOf(part);
  const cards = [effectStudio(part)];
  if (!devices.length) return cards;
  // Whatever holds these lights: the device itself, or the headers' board.
  const indices = targetsOf(part);
  cards.push(reviveButton(part !== "all" && indices.length === 1 ? indices[0] : null));
  // Software only reaches the fans that are wired to the motherboard.
  if (part === "case" && headers.length) cards.push(h("p", { className: "hint" }, t("control.fansStuck")));
  if (part === "all") {
    cards.push(h("h4", {}, t("control.found")), foundList(devices));
  } else {
    cards.push(
      h(
        "details",
        { id: "rgb-advanced" },
        h("summary", {}, t("control.advanced")),
        headers.length && !headers[0].device.steady ? headerCards(headers) : null,
        own.map((device) => deviceCard(device)),
        headers.length && headers[0].device.steady && !own.length ? deviceCard(headers[0].device, t("control.allFans"), t("control.together")) : null,
      ),
    );
  }
  return cards;
}

function rgbPanel() {
  const part = rgb.part;
  return h(
    "section",
    { className: "rgb-panel", "aria-label": t(`control.heading.${part}`) },
    h("h3", {}, t(`control.heading.${part}`)),
    h("p", { className: "hint" }, t(`control.about.${part}`)),
    partCards(part),
  );
}

function rgbTabs() {
  const parts = Object.keys(RGB_PARTS).filter(shown);
  return h(
    "div",
    { className: "rgb-tabs" },
    parts.map((part) =>
      h(
        "button",
        {
          type: "button",
          "aria-pressed": String(part === rgb.part),
          "aria-label": t(`control.part.${part}`),
          onclick: () => pickPart(part),
        },
        t(`control.part.${part}`),
        countOf(part) ? h("small", {}, countOf(part)) : null,
      ),
    ),
  );
}

/** What stands between the user and the lights, if anything. */
function rgbSetup(view) {
  const step = (key, command) =>
    h(
      "div",
      { className: "rgb-setup" },
      h("div", {}, h("strong", {}, t(`control.${key}.title`)), h("p", {}, t(`control.${key}.text`))),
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

/** Runs a command about saved looks, then shows the new list. */
async function profileDo(command, args) {
  await call(command, args).catch(() => {});
  rgb.seen = "";
  await loadRgb();
}

/** Saving how the lights look, and giving games a look of their own. */
function rgbProfiles() {
  if (!rgb.view?.devices.length || !rgb.profiles) return null;
  const { names, games } = rgb.profiles;
  const name = h("input", { type: "text", dir: "auto", maxLength: 40, placeholder: t("profiles.name"), "aria-label": t("profiles.name") });
  const save = () => {
    const value = name.value.trim() || t("profiles.default", { n: names.length + 1 });
    profileDo("rgb_profile_save", { name: value });
  };
  const options = (list) => list.map(([value, label]) => h("option", { value }, label));
  const titles = state.snapshot.games.map((game) => [game.id, nameOf(game)]);
  const game = h("select", { "aria-label": t("profiles.game") }, options(titles));
  const look = h("select", { "aria-label": t("profiles.look") }, options(names.map((n) => [n, n])));
  return h(
    "section",
    { className: "group" },
    h("h4", {}, t("profiles.title")),
    h(
      "div",
      { className: "sheet" },
      h("div", { className: "row" }, name, h("button", { type: "button", onclick: save }, t("profiles.save"))),
      names.map((profile) =>
        h(
          "div",
          { className: "row" },
          h("b", { dir: "auto" }, profile),
          h(
            "div",
            { className: "buttons" },
            h("button", { type: "button", onclick: () => rgbDo("rgb_profile_apply", { name: profile }) }, t("profiles.apply")),
            h("button", { type: "button", onclick: () => profileDo("rgb_profile_delete", { name: profile }) }, t("profiles.delete")),
          ),
        ),
      ),
      names.length
        ? h(
            "div",
            { className: "row" },
            h("span", {}, t("profiles.whilePlaying")),
            h(
              "div",
              { className: "buttons" },
              game,
              look,
              h("button", { type: "button", onclick: () => profileDo("rgb_profile_game", { id: game.value, name: look.value }) }, t("profiles.set")),
            ),
          )
        : null,
      titles
        .filter(([id]) => games[id])
        .map(([id, title]) =>
          h(
            "div",
            { className: "row" },
            h("span", { dir: "auto" }, `${title} ← ${games[id]}`),
            h("button", { type: "button", onclick: () => profileDo("rgb_profile_game", { id, name: null }) }, t("profiles.delete")),
          ),
        ),
    ),
  );
}

function renderControl() {
  if (state.page !== "control" || !state.snapshot) return;
  const page = document.getElementById("control");
  const scroll = page.scrollTop;
  const view = rgb.view;
  rgb.seen = JSON.stringify([view, rgb.busy, rgb.profiles]);
  if (!shown(rgb.part)) rgb.part = "all";
  const content = [
    h(
      "div",
      { className: "rgb-title" },
      h("h2", {}, t("control.title")),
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
    rgbDoctor(view),
    rgbTabs(),
    h("div", { className: "rgb-stage" }, rgbPreview(), rgbPanel()),
    rgbProfiles(),
    h(
      "details",
      { className: "rgb-help", id: "rgb-help" },
      h("summary", {}, t("control.help")),
      ["help.case", "help.z5", "help.report", "help.gpu", "help.other", "help.limits"].map((key) => h("p", {}, t(`control.${key}`))),
    ),
  ];
  // Keep what was opened open across redraws.
  const open = [...page.querySelectorAll("details[open]")].map((details) => details.id);
  page.replaceChildren(...content.flat().filter(Boolean));
  for (const id of open) page.querySelector(`#${id}`)?.setAttribute("open", "");
  page.scrollTop = scroll;
}
