// The Cleaner and Drives pages. Rust does the work (clean.rs, disks.rs); this
// file draws it. Uses `state`, `t`, `call`, `invoke`, `toast` and
// `savePreferences` from app.js.

const tools = {
  ram: null,
  scan: null,
  disks: null,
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
  try {
    await work();
  } catch {
    // Already explained by `call`.
  }
  tools.busy = "";
  tools.seen = "";
  await loadTools();
}

async function loadTools() {
  clearTimeout(tools.timer);
  const page = state.page;
  if (page === "cleaner") {
    tools.ram = await invoke("ram_view").catch(() => tools.ram);
    tools.scan ??= await invoke("temp_scan").catch(() => null);
  } else if (page === "drives") {
    tools.disks = await invoke("disks_view").catch(() => tools.disks);
  } else return;
  if (state.page !== page) return;
  // Redrawn only on a change, so an opened list stays where it is.
  if (JSON.stringify([page, tools.ram, tools.scan, tools.disks, tools.busy]) !== tools.seen) renderTools();
  tools.timer = setTimeout(loadTools, page === "cleaner" ? 4000 : 5000);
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
      h("h3", {}, t("ram.title")),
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
    h("header", {}, h("h3", {}, t("temp.title"))),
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
        tools.busy === "temp" ? t("control.wait") : `${t("temp.clean")} (${size(total)})`,
      ),
      h("button", { type: "button", disabled: tools.busy !== "", onclick: rescan }, t("temp.scan")),
    ),
  );
}

// ---------- drives ----------

/** What one smartctl report says, judged the way CrystalDiskInfo does. */
function driveFacts(report) {
  const nvme = report.nvme_smart_health_information_log;
  const attributes = report.ata_smart_attributes?.table ?? [];
  const attribute = (id) => attributes.find((a) => a.id === id);
  const raw = (id) => attribute(id)?.raw?.value ?? 0;
  const solid = Boolean(nvme) || report.rotation_rate === 0;
  const temperature = report.temperature?.current ?? nvme?.temperature ?? null;
  let life = null;
  if (nvme) life = Math.max(0, 100 - (nvme.percentage_used ?? 0));
  else if (solid) life = [231, 202, 233, 177].map((id) => attribute(id)?.value).find((v) => v !== undefined && v <= 100) ?? null;

  const bad =
    report.smart_status?.passed === false ||
    attributes.some((a) => a.thresh > 0 && a.value <= a.thresh && a.flags?.prefailure) ||
    Boolean(nvme && (nvme.critical_warning || nvme.available_spare < nvme.available_spare_threshold));
  // Reallocated, pending and uncorrectable sectors.
  const caution =
    [5, 197, 198].some((id) => (raw(id) & 0xffffffff) > 0) ||
    Boolean(nvme && (nvme.media_errors > 0 || (nvme.percentage_used ?? 0) >= 90)) ||
    (temperature !== null && temperature >= (solid ? 70 : 50));
  const known = report.smart_status !== undefined || Boolean(nvme) || attributes.length > 0;

  // NVMe counts in thousands of 512 byte blocks.
  const sectors = (id) => (attribute(id) ? raw(id) * (report.logical_block_size ?? 512) : null);
  return {
    name: report.model_name ?? report.device?.name ?? "?",
    kind: nvme ? "NVMe SSD" : solid ? "SATA SSD" : "HDD",
    capacity: report.user_capacity?.bytes ?? report.nvme_total_capacity ?? null,
    temperature,
    life,
    health: !known ? "unknown" : bad ? "bad" : caution ? "caution" : "good",
    hours: report.power_on_time?.hours ?? null,
    cycles: report.power_cycle_count ?? null,
    written: nvme ? nvme.data_units_written * 512000 : sectors(241),
    read: nvme ? nvme.data_units_read * 512000 : sectors(242),
    unsafe: nvme?.unsafe_shutdowns ?? (attribute(174) ?? attribute(192) ? raw(174) || raw(192) : null),
    firmware: report.firmware_version ?? null,
    serial: report.serial_number ?? null,
    link: report.interface_speed?.current?.string ?? report.device?.protocol ?? null,
    rpm: report.rotation_rate > 0 ? report.rotation_rate : null,
    details: nvme
      ? Object.entries(nvme)
          .filter(([, value]) => typeof value === "number")
          .map(([name, value]) => [name.replaceAll("_", " "), value])
      : attributes.map((a) => [
          `${a.id.toString(16).toUpperCase().padStart(2, "0")} ${a.name.replaceAll("_", " ")}`,
          `${a.value} / ${a.worst} / ${a.thresh} · ${a.raw?.string ?? a.raw?.value}`,
        ]),
  };
}

function driveCard(report) {
  const drive = driveFacts(report);
  const tb = (bytes) => (bytes >= 1e12 ? `${(bytes / 1e12).toFixed(2)} TB` : `${Math.round(bytes / 1e9)} GB`);
  const facts = [
    ["drives.hours", drive.hours === null ? null : drive.hours.toLocaleString("en")],
    ["drives.cycles", drive.cycles],
    ["drives.written", drive.written === null ? null : tb(drive.written)],
    ["drives.read", drive.read === null ? null : tb(drive.read)],
    ["drives.unsafe", drive.unsafe],
    ["drives.rpm", drive.rpm],
    ["drives.link", drive.link],
    ["drives.firmware", drive.firmware],
    ["drives.serial", drive.serial],
  ].filter(([, value]) => value !== null && value !== undefined);
  const hot = drive.temperature !== null && drive.temperature >= (drive.kind === "HDD" ? 50 : 70);
  return h(
    "section",
    { className: "tool-card drive", "data-health": drive.health },
    h(
      "header",
      {},
      h(
        "div",
        {},
        h("h3", { dir: "ltr" }, drive.name),
        h("p", { className: "hint", dir: "ltr" }, [drive.kind, drive.capacity ? tb(drive.capacity) : null].filter(Boolean).join(" · ")),
      ),
    ),
    h(
      "div",
      { className: "drive-main" },
      h(
        "div",
        { className: "figure health" },
        h("span", {}, t("drives.health")),
        h("b", {}, t(`drives.health.${drive.health}`)),
        drive.life === null ? null : h("small", { dir: "ltr" }, `${drive.life}%`),
      ),
      h(
        "div",
        { className: hot ? "figure hot" : "figure" },
        h("span", {}, t("drives.temperature")),
        h("b", { dir: "ltr" }, drive.temperature === null ? "—" : `${drive.temperature} °C`),
      ),
    ),
    h(
      "dl",
      {},
      facts.map(([key, value]) => h("div", {}, h("dt", {}, t(key)), h("dd", { dir: "ltr" }, String(value)))),
    ),
    drive.details.length
      ? h(
          "details",
          {},
          h("summary", {}, t("drives.smart")),
          h(
            "table",
            { dir: "ltr" },
            drive.details.map(([name, value]) => h("tr", {}, h("td", {}, name), h("td", {}, String(value)))),
          ),
        )
      : null,
  );
}

function drivesContent() {
  const view = tools.disks;
  if (!view) return [h("p", { className: "hint" }, t("control.wait"))];
  const step = (key, work) =>
    h(
      "div",
      { className: "rgb-setup" },
      h("div", {}, h("strong", {}, t(`drives.${key}.title`)), h("p", {}, t(`drives.${key}.text`))),
      h(
        "button",
        { type: "button", className: "primary", disabled: tools.busy !== "", onclick: () => toolDo(key, work) },
        t(tools.busy === key ? "control.wait" : `drives.${key}.button`),
      ),
    );
  const drives = Array.isArray(view.drives) ? view.drives : [];
  return [
    !view.installed ? step("install", () => call("disks_install")) : null,
    view.installed && !view.live ? step("start", () => call("disks_read")) : null,
    view.live && !drives.length ? h("p", { className: "rgb-setup" }, t("drives.none")) : null,
    h("div", { className: "drives" }, drives.map(driveCard)),
  ];
}

function renderTools() {
  if ((state.page !== "cleaner" && state.page !== "drives") || !state.snapshot) return;
  const page = document.getElementById(state.page);
  const scroll = page.scrollTop;
  const open = [...page.querySelectorAll("details")].map((details) => details.open);
  tools.seen = JSON.stringify([state.page, tools.ram, tools.scan, tools.disks, tools.busy]);
  const content =
    state.page === "cleaner"
      ? [h("h2", {}, t("nav.cleaner")), ramCard(), tempCard()]
      : [h("h2", {}, t("nav.drives")), h("p", { className: "hint" }, t("drives.intro")), ...drivesContent()];
  page.replaceChildren(...content.filter(Boolean));
  page.querySelectorAll("details").forEach((details, at) => (details.open = Boolean(open[at])));
  page.scrollTop = scroll;
}
