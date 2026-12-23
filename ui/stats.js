// The Stats page: what the PC is made of and how it is doing. Load and memory
// come with every snapshot; temperatures, power, clocks and fans from the
// sensor reader (stats.rs), drives from disks.rs. Uses `tools`, `toolDo`,
// `size`, `isolated` and `meter` from tools.js, `state` and `t` from app.js.

const STATS_TABS = ["overview", "cpu", "gpu", "memory", "board", "drives", "system"];
/** Readings kept for the graphs: two minutes. */
const KEPT = 60;

const stats = {
  tab: "overview",
  sensors: null,
  disks: null,
  specs: null,
  history: {},
  timer: 0,
  rounds: 0,
};

async function loadStats() {
  clearTimeout(stats.timer);
  if (state.page !== "stats") return;
  stats.specs ??= await invoke("specs").catch(() => null);
  stats.sensors = await invoke("sensors_view").catch(() => stats.sensors);
  // Drives change slowly.
  if (!stats.disks || stats.tab === "drives" || stats.rounds % 3 === 0) {
    stats.disks = await invoke("disks_view").catch(() => stats.disks);
  }
  stats.rounds += 1;
  if (state.page !== "stats") return;
  remember();
  renderStats();
  stats.timer = setTimeout(loadStats, 2000);
}

// ---------- readings ----------

const hardwareOf = (...kinds) => (stats.sensors?.hardware ?? []).filter((item) => kinds.includes(item.kind));

/** The first sensor of this kind whose name matches, trying each pattern in turn. */
function sensor(hardware, kind, ...names) {
  const of = hardware?.sensors.filter((item) => item.kind === kind) ?? [];
  for (const name of names) {
    const found = of.find((item) => name.test(item.name));
    if (found) return found.value;
  }
  return null;
}

const highest = (hardware, kind, name) => {
  const values = (hardware?.sensors ?? []).filter((s) => s.kind === kind && name.test(s.name)).map((s) => s.value);
  return values.length ? Math.max(...values) : null;
};

function cpuReadings() {
  const [cpu] = hardwareOf("Cpu");
  const snapshot = state.snapshot.stats;
  return {
    hardware: cpu,
    name: cpu?.name ?? stats.specs?.cpu ?? snapshot.cpu_name,
    load: snapshot.cpu === null ? sensor(cpu, "Load", /total/i) : snapshot.cpu * 100,
    temperature: sensor(cpu, "Temperature", /tctl|tdie/i, /package/i, /core average/i, /./),
    power: sensor(cpu, "Power", /package/i),
    clock: highest(cpu, "Clock", /^core/i),
  };
}

function gpuReadings() {
  // A separate card says more than the graphics inside the processor.
  const cards = hardwareOf("GpuNvidia", "GpuAmd", "GpuIntel");
  const gpu = [...cards].sort((a, b) => b.sensors.length - a.sensors.length)[0];
  const snapshot = state.snapshot.stats;
  const used = sensor(gpu, "SmallData", /^gpu memory used/i, /d3d dedicated memory used/i);
  const total = sensor(gpu, "SmallData", /^gpu memory total/i);
  return {
    hardware: gpu,
    name: gpu?.name ?? stats.specs?.gpu ?? snapshot.gpu_name,
    load: sensor(gpu, "Load", /^gpu core$/i) ?? (snapshot.gpu === null ? null : snapshot.gpu * 100),
    temperature: sensor(gpu, "Temperature", /^gpu core$/i, /./),
    hotspot: sensor(gpu, "Temperature", /hot ?spot/i),
    power: sensor(gpu, "Power", /package|board|total/i, /./),
    clock: sensor(gpu, "Clock", /^gpu core$/i),
    memoryClock: sensor(gpu, "Clock", /^gpu memory$/i),
    fan: sensor(gpu, "Fan", /./),
    vramUsed: used === null ? snapshot.vram_used : used * 1024 ** 2,
    vramTotal: total === null ? (stats.specs?.vram ?? snapshot.vram_total) : total * 1024 ** 2,
  };
}

function boardReadings() {
  const [board] = hardwareOf("Motherboard");
  const fans = (board?.sensors ?? []).filter((s) => s.kind === "Fan" && s.value > 0);
  return {
    hardware: board,
    temperature: sensor(board, "Temperature", /system|motherboard|chipset/i, /./),
    fans,
  };
}

function remember() {
  const cpu = cpuReadings();
  const gpu = gpuReadings();
  const readings = {
    "cpu.load": cpu.load,
    "cpu.temperature": cpu.temperature,
    "cpu.power": cpu.power,
    "gpu.load": gpu.load,
    "gpu.temperature": gpu.temperature,
    "gpu.power": gpu.power,
  };
  for (const [key, value] of Object.entries(readings)) {
    stats.history[key] = [...(stats.history[key] ?? []), value].slice(-KEPT);
  }
}

// ---------- drawing ----------

const degrees = (value) => (value === null ? "—" : `${Math.round(value)} °C`);
const watts = (value) => (value === null ? "—" : `${value.toFixed(value < 100 ? 1 : 0)} W`);
const percent = (value) => (value === null ? "—" : `${Math.round(value)}%`);
const megahertz = (value) => (value === null ? "—" : `${Math.round(value)} MHz`);
const heat = (value) => (value === null ? "" : value >= 85 ? "hot" : value >= 70 ? "warm" : "cool");

function sparkline(key, top) {
  const points = stats.history[key] ?? [];
  const known = points.filter((value) => value !== null);
  if (known.length < 2) return null;
  const high = top ?? Math.max(10, ...known) * 1.15;
  const line = points
    .map((value, at) => (value === null ? null : `${KEPT - points.length + at},${30 - (Math.min(value, high) / high) * 28}`))
    .filter(Boolean)
    .join(" ");
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", `0 0 ${KEPT - 1} 31`);
  svg.setAttribute("preserveAspectRatio", "none");
  const path = document.createElementNS("http://www.w3.org/2000/svg", "polyline");
  path.setAttribute("points", line);
  svg.append(path);
  return svg;
}

/** A big number with its graph. */
function gauge(label, value, key, top, tone = "") {
  return h(
    "div",
    { className: `gauge ${tone}` },
    h("span", {}, t(label)),
    h("b", { dir: "ltr" }, value),
    key ? sparkline(key, top) : null,
  );
}

function facts(list) {
  return h(
    "dl",
    { className: "facts" },
    list
      .filter(([, value]) => value !== null && value !== undefined && value !== "")
      .map(([key, value]) => h("div", {}, h("dt", {}, t(key)), h("dd", { dir: "ltr" }, String(value)))),
  );
}

const statCard = (title, subtitle, ...content) =>
  h(
    "section",
    { className: "tool-card" },
    h("header", {}, h("h3", {}, title), subtitle ? h("span", { className: "tag", dir: "ltr" }, subtitle) : null),
    ...content,
  );

const UNITS = {
  Temperature: "°C",
  Power: "W",
  Load: "%",
  Clock: "MHz",
  Fan: "RPM",
  Control: "%",
  Voltage: "V",
  Current: "A",
  Level: "%",
  SmallData: "MB",
  Data: "GB",
};

/** Every reading of a device, grouped by what it measures. */
function allReadings(hardware) {
  if (!hardware) return null;
  const groups = Object.keys(UNITS)
    .map((kind) => [kind, hardware.sensors.filter((item) => item.kind === kind)])
    .filter(([, list]) => list.length);
  if (!groups.length) return null;
  return h(
    "div",
    { className: "readings" },
    groups.map(([kind, list]) =>
      h(
        "div",
        {},
        h("h4", {}, t(`sensor.${kind}`)),
        h(
          "table",
          { dir: "ltr" },
          list.map((item) => {
            const digits = kind === "Voltage" ? 3 : ["Fan", "Clock", "SmallData"].includes(kind) ? 0 : 1;
            return h("tr", {}, h("td", {}, item.name), h("td", {}, `${item.value.toFixed(digits)} ${UNITS[kind]}`));
          }),
        ),
      ),
    ),
  );
}

function setupBox(key, busy, work) {
  return h(
    "div",
    { className: "rgb-setup" },
    h("div", {}, h("strong", {}, t(`${key}.title`)), h("p", {}, t(`${key}.text`))),
    h(
      "button",
      { type: "button", className: "primary", disabled: tools.busy !== "", onclick: () => toolDo(busy, work) },
      t(tools.busy === busy ? "control.wait" : `${key}.button`),
    ),
  );
}

/** What is still missing before temperatures and power can be read. */
function sensorSetup() {
  const view = stats.sensors;
  if (!view) return null;
  return [
    view.driver ? null : setupBox("stats.driver", "driver", () => call("sensors_driver")),
    view.live ? null : setupBox("stats.sensors", "sensors", () => call("sensors_start")),
  ];
}

const uptime = (seconds) => {
  const [days, hours, minutes] = [Math.floor(seconds / 86400), Math.floor(seconds / 3600) % 24, Math.floor(seconds / 60) % 60];
  return `${days ? `${days}d ` : ""}${hours}h ${minutes}m`;
};

const driveList = () => (Array.isArray(stats.disks?.drives) ? stats.disks.drives.map(driveFacts) : []);

function overviewTile(tab, title, name, big, tone, lines, level, graphKey) {
  return h(
    "button",
    {
      type: "button",
      className: "stat-tile",
      "data-part": tab,
      onclick: () => {
        stats.tab = tab;
        loadStats();
      },
    },
    h("span", { className: "stat-title" }, title),
    h("small", { dir: "auto" }, name ?? "—"),
    h("b", { className: tone, dir: "ltr" }, big),
    h(
      "span",
      { className: "stat-lines" },
      lines.map(([label, value]) => h("span", {}, h("span", {}, t(label)), h("span", { dir: "ltr" }, value))),
    ),
    graphKey ? sparkline(graphKey, 100) : level === null ? null : meter(level),
  );
}

function overview() {
  const cpu = cpuReadings();
  const gpu = gpuReadings();
  const board = boardReadings();
  const { ram_used, ram_total } = state.snapshot.stats;
  const share = ram_total ? ram_used / ram_total : 0;
  const drives = driveList();
  const temperatures = drives.map((d) => d.temperature).filter((v) => v !== null);
  const hottest = temperatures.length ? Math.max(...temperatures) : null;
  const worst = ["bad", "caution", "unknown", "good"].find((health) => drives.some((d) => d.health === health));
  const power = [cpu.power, gpu.power].filter((v) => v !== null);
  return [
    sensorSetup(),
    h(
      "div",
      { className: "stat-grid" },
      overviewTile("cpu", t("stats.tab.cpu"), cpu.name, cpu.temperature === null ? percent(cpu.load) : degrees(cpu.temperature), heat(cpu.temperature), [
        ["stats.load", percent(cpu.load)],
        ["stats.power", watts(cpu.power)],
        ["stats.clock", megahertz(cpu.clock)],
      ], null, "cpu.load"),
      overviewTile("gpu", t("stats.tab.gpu"), gpu.name, gpu.temperature === null ? percent(gpu.load) : degrees(gpu.temperature), heat(gpu.temperature), [
        ["stats.load", percent(gpu.load)],
        ["stats.power", watts(gpu.power)],
        ["stats.vram", gpu.vramUsed === null || gpu.vramUsed === undefined ? "—" : size(gpu.vramUsed)],
      ], null, "gpu.load"),
      overviewTile("memory", t("stats.tab.memory"), ram_total ? size(ram_total) : null, percent(share * 100), "", [
        ["stats.used", size(ram_used)],
        ["stats.free", size(ram_total - ram_used)],
      ], share),
      overviewTile("board", t("stats.tab.board"), stats.specs?.board, degrees(board.temperature), heat(board.temperature), [
        ["stats.fans", board.fans.length ? String(board.fans.length) : "—"],
        ["stats.fastest", board.fans.length ? `${Math.round(Math.max(...board.fans.map((f) => f.value)))} RPM` : "—"],
      ], null),
      overviewTile("drives", t("stats.tab.drives"), drives.map((d) => d.name).join("، ") || t("stats.drives.off"), degrees(hottest), hottest === null ? "" : hottest >= 60 ? "hot" : "cool", [
        ["drives.health", worst ? t(`drives.health.${worst}`) : "—"],
        ["stats.count", drives.length ? String(drives.length) : "—"],
      ], null),
      overviewTile("system", t("stats.power.title"), t("stats.power.hint"), watts(power.length ? power.reduce((a, b) => a + b) : null), "", [
        ["stats.tab.cpu", watts(cpu.power)],
        ["stats.tab.gpu", watts(gpu.power)],
        ["stats.uptime", stats.specs ? uptime(stats.specs.uptime) : "—"],
      ], null),
    ),
  ];
}

function cpuTab() {
  const cpu = cpuReadings();
  const specs = stats.specs;
  return [
    sensorSetup(),
    statCard(
      cpu.name ?? t("stats.tab.cpu"),
      specs ? `${specs.cores}C / ${specs.threads}T` : null,
      h(
        "div",
        { className: "gauges" },
        gauge("drives.temperature", degrees(cpu.temperature), "cpu.temperature", 100, heat(cpu.temperature)),
        gauge("stats.load", percent(cpu.load), "cpu.load", 100),
        gauge("stats.power", watts(cpu.power), "cpu.power"),
        gauge("stats.clock", megahertz(cpu.clock)),
      ),
      facts([
        ["stats.cores", specs?.cores],
        ["stats.threads", specs?.threads],
      ]),
      allReadings(cpu.hardware),
    ),
  ];
}

function gpuTab() {
  const gpu = gpuReadings();
  const share = gpu.vramTotal ? gpu.vramUsed / gpu.vramTotal : 0;
  return [
    sensorSetup(),
    statCard(
      gpu.name ?? t("stats.tab.gpu"),
      gpu.vramTotal ? size(gpu.vramTotal) : null,
      h(
        "div",
        { className: "gauges" },
        gauge("drives.temperature", degrees(gpu.temperature), "gpu.temperature", 100, heat(gpu.temperature)),
        gauge("stats.load", percent(gpu.load), "gpu.load", 100),
        gauge("stats.power", watts(gpu.power), "gpu.power"),
        gauge("stats.clock", megahertz(gpu.clock)),
      ),
      meter(share),
      facts([
        ["stats.vram", gpu.vramUsed === null || gpu.vramUsed === undefined ? null : size(gpu.vramUsed)],
        ["stats.hotspot", gpu.hotspot === null ? null : degrees(gpu.hotspot)],
        ["stats.memoryClock", gpu.memoryClock === null ? null : megahertz(gpu.memoryClock)],
        ["stats.fanSpeed", gpu.fan === null ? null : `${Math.round(gpu.fan)} RPM`],
      ]),
      allReadings(gpu.hardware),
    ),
  ];
}

function memoryTab() {
  const { ram_used, ram_total, ram_cached } = state.snapshot.stats;
  const modules = stats.specs?.modules ?? [];
  return [
    statCard(
      t("stats.tab.memory"),
      ram_total ? size(ram_total) : null,
      meter(ram_total ? ram_used / ram_total : 0),
      h(
        "div",
        { className: "gauges" },
        gauge("stats.used", size(ram_used)),
        gauge("stats.free", size(ram_total - ram_used)),
        gauge("stats.cached", size(ram_cached)),
      ),
    ),
    h(
      "div",
      { className: "drives" },
      modules.map((module, at) =>
        statCard(
          t("stats.module", { number: at + 1 }),
          [size(module.bytes), module.kind].filter(Boolean).join(" · "),
          facts([
            ["stats.speed", module.speed ? `${module.speed} MT/s` : null],
            ["stats.maker", module.maker],
            ["stats.part", module.part],
          ]),
        ),
      ),
    ),
  ];
}

function boardTab() {
  const board = boardReadings();
  const specs = stats.specs;
  return [
    sensorSetup(),
    statCard(
      specs?.board ?? board.hardware?.name ?? t("stats.tab.board"),
      specs?.board_maker,
      facts([
        ["stats.bios", specs?.bios],
        ["stats.biosDate", specs?.bios_date],
      ]),
      allReadings(board.hardware),
      // Power supplies that report over USB.
      hardwareOf("Psu").map((psu) => [h("h3", { dir: "ltr" }, psu.name), allReadings(psu)]),
    ),
  ];
}

function systemTab() {
  const specs = stats.specs;
  if (!specs) return [h("p", { className: "hint" }, t("control.wait"))];
  const memory = specs.modules[0];
  const drives = driveList()
    .map((d) => d.name)
    .join(", ");
  return [
    statCard(
      t("stats.tab.system"),
      specs.computer,
      facts([
        ["stats.os", specs.windows],
        ["stats.build", specs.build],
        ["stats.tab.cpu", specs.cpu && `${specs.cpu} (${specs.cores}C / ${specs.threads}T)`],
        ["stats.tab.gpu", specs.gpu && [specs.gpu, specs.vram ? size(specs.vram) : null].filter(Boolean).join(" · ")],
        ["stats.tab.memory", specs.memory ? [size(specs.memory), memory?.kind, memory?.speed ? `${memory.speed} MT/s` : null].filter(Boolean).join(" · ") : null],
        ["stats.tab.board", [specs.board_maker, specs.board].filter(Boolean).join(" ")],
        ["stats.bios", specs.bios],
        ["stats.tab.drives", drives],
        ["stats.display", specs.display && `${specs.display[0]} × ${specs.display[1]} @ ${specs.display[2]} Hz`],
        ["stats.uptime", uptime(specs.uptime)],
      ]),
    ),
  ];
}

// ---------- drives (disks.rs) ----------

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
  const view = stats.disks;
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


function renderStats() {
  if (state.page !== "stats" || !state.snapshot) return;
  const page = document.getElementById("stats");
  const scroll = page.scrollTop;
  // Keeps what was opened open, and the keyboard where it was.
  const open = [...page.querySelectorAll("details")].map((details) => details.open);
  const focused = [...page.querySelectorAll("button, summary")].indexOf(document.activeElement);
  const content = {
    overview,
    cpu: cpuTab,
    gpu: gpuTab,
    memory: memoryTab,
    board: boardTab,
    drives: drivesContent,
    system: systemTab,
  }[stats.tab]();
  page.replaceChildren(
    ...[
      h("h2", {}, t("nav.stats")),
      segmented(
        STATS_TABS.map((tab) => [tab, t(`stats.tab.${tab}`)]),
        stats.tab,
        (tab) => {
          stats.tab = tab;
          renderStats();
          loadStats();
        },
      ),
      content,
    ]
      .flat(Infinity)
      .filter(Boolean),
  );
  page.querySelectorAll("details").forEach((details, at) => (details.open = Boolean(open[at])));
  if (focused >= 0) page.querySelectorAll("button, summary")[focused]?.focus({ preventScroll: true });
  page.scrollTop = scroll;
}
