// The Cleaner page, and what it shares with the Stats page (stats.js). Rust
// does the work (clean.rs); this file draws it. Uses `state`, `t`, `call`, `invoke`, `toast` and
// `savePreferences` from app.js.

const tools = {
  ram: null,
  scan: null,
  /** Places ticked for cleaning. The ones whose loss costs something start off. */
  chosen: new Set(["temp", "windows", "dumps", "thumbnails"]),
  busy: "",
  timer: 0,
  seen: "",
};

const GB = 1024 ** 3;
/** Keeps a size in one piece inside a right-to-left sentence. */
const isolated = (bytes) => `\u2066${size(bytes)}\u2069`;

const size = (bytes) => {
  if (bytes >= GB) return `${(bytes / GB).toFixed(1)} GB`;
  if (bytes >= 1024 ** 2) return `${Math.round(bytes / 1024 ** 2)} MB`;
  return `${Math.round(bytes / 1024)} KB`;
};

function meter(share, warn = 0.9) {
  return h(
    "div",
    { className: "meter", "data-full": String(share >= warn) },
    h("i", { style: `width: ${Math.round(Math.min(1, share || 0) * 100)}%` }),
  );
}

/** Runs one command at a time, showing that it is busy. */
async function toolDo(name, work) {
  if (tools.busy) return;
  tools.busy = name;
  renderTools();
  renderStats();
  try {
    await work();
  } catch {
    // Already explained by `call`.
  }
  tools.busy = "";
  tools.seen = "";
  await Promise.all([loadTools(), loadStats()]);
}

async function loadTools() {
  clearTimeout(tools.timer);
  if (state.page !== "cleaner") return;
  tools.ram = await invoke("ram_view").catch(() => tools.ram);
  tools.scan ??= await invoke("temp_scan").catch(() => null);
  if (state.page !== "cleaner") return;
  // Redrawn only on a change, so an opened list stays where it is.
  if (JSON.stringify([tools.ram, tools.scan, tools.busy]) !== tools.seen) renderTools();
  tools.timer = setTimeout(loadTools, 4000);
}

// ---------- memory ----------

function ramCard() {
  const ram = tools.ram;
  const last = ram?.last;
  const figure = (label, bytes, good) =>
    h(
      "div",
      { className: good ? "figure good" : "figure" },
      h("span", {}, label),
      h("b", { dir: "ltr" }, bytes === undefined ? "—" : `${(bytes / GB).toFixed(1)} GB`),
    );
  return h(
    "section",
    { className: "tool-card" },
    h(
      "header",
      {},
      h("h3", {}, glyph("memory"), t("ram.title")),
      last ? h("span", { className: "tag" }, `${t(last.automatic ? "ram.automatic" : "ram.manual")} · ${last.at}`) : null,
    ),
    ram ? meter(ram.used / ram.total) : null,
    ram ? h("p", { className: "hint" }, t("ram.using", { used: isolated(ram.used), total: isolated(ram.total) })) : null,
    h(
      "div",
      { className: "ram-result" },
      figure(t("ram.before"), last?.before),
      figure(t("ram.after"), last?.after, Boolean(last)),
      h(
        "div",
        { className: "ram-names" },
        last
          ? last.names.map((name) => h("span", { className: "tag", dir: "ltr" }, name))
          : h("p", { className: "hint" }, t("ram.never")),
      ),
      h(
        "button",
        {
          type: "button",
          className: "primary",
          disabled: tools.busy !== "",
          onclick: () => toolDo("ram", () => call("ram_clean")),
        },
        t(tools.busy === "ram" ? "control.wait" : "ram.now"),
      ),
    ),
    row(
      t("ram.auto"),
      segmented(
        ["off", "game", "always"].map((value) => [value, t(`ram.auto.${value}`)]),
        state.snapshot.preferences.ram_auto,
        async (ram_auto) => {
          await savePreferences({ ram_auto });
          renderTools();
        },
      ),
      t("ram.hint"),
    ),
  );
}

// ---------- temporary files ----------

function tempCard() {
  const scan = tools.scan;
  const found = scan?.found ?? [];
  const total = found.filter((item) => tools.chosen.has(item.id)).reduce((sum, item) => sum + item.bytes, 0);
  const rescan = () =>
    toolDo("scan", async () => {
      tools.scan = await call("temp_scan");
    });
  const clean = () =>
    toolDo("temp", async () => {
      const ids = found.map((item) => item.id).filter((id) => tools.chosen.has(id));
      toast(t("temp.freed", { size: isolated(await call("temp_clean", { ids })) }));
      tools.scan = await call("temp_scan");
    });
  return h(
    "section",
    { className: "tool-card" },
    h("header", {}, h("h3", {}, glyph("cleaner"), t("temp.title"))),
    h(
      "div",
      { className: "volumes" },
      (scan?.volumes ?? []).map((volume) =>
        h(
          "div",
          {},
          h("b", { dir: "ltr" }, volume.name),
          meter(1 - volume.free / volume.total),
          h("span", { className: "hint" }, t("temp.free", { free: isolated(volume.free), total: isolated(volume.total) })),
        ),
      ),
    ),
    scan ? null : h("p", { className: "hint" }, t("control.wait")),
    found.map((item) =>
      h(
        "label",
        { className: "temp-row" },
        h("input", {
          type: "checkbox",
          checked: tools.chosen.has(item.id),
          "aria-label": t(`temp.${item.id}`),
          onchange: (e) => {
            tools.chosen[e.target.checked ? "add" : "delete"](item.id);
            renderTools();
          },
        }),
        h("div", {}, h("b", {}, t(`temp.${item.id}`)), h("p", { className: "hint" }, t(`temp.${item.id}.hint`))),
        h("span", { dir: "ltr" }, size(item.bytes)),
      ),
    ),
    h(
      "div",
      { className: "buttons" },
      h(
        "button",
        { type: "button", className: "primary", disabled: tools.busy !== "" || !total, onclick: clean },
        tools.busy === "temp" ? t("control.wait") : `${t("temp.clean")} (${isolated(total)})`,
      ),
      h("button", { type: "button", disabled: tools.busy !== "", onclick: rescan }, t("temp.scan")),
    ),
  );
}

function renderTools() {
  if (state.page !== "cleaner" || !state.snapshot) return;
  const page = document.getElementById("cleaner");
  const scroll = page.scrollTop;
  tools.seen = JSON.stringify([tools.ram, tools.scan, tools.busy]);
  page.replaceChildren(h("h2", {}, t("nav.cleaner")), ramCard(), tempCard());
  page.scrollTop = scroll;
}
