// Small line icons on a 24px grid, for the navigation and the Stats page.

const PATHS = {
  library: "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z",
  playtime: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM12 7v5l3.5 2",
  control: "M9 18h6M10 21h4M12 3a6 6 0 0 0-3.5 10.9c.6.5.9 1.2.9 2V16h5.2v-.1c0-.8.3-1.500.9-2A6 6 0 0 0 12 3Z",
  guide: "M4 5a3 3 0 0 1 3-2h13v15H7a3 3 0 0 0-3 2ZM4 20V5M7 21h13v-3M9 8h7M9 12h5",
  cleaner: "M14 3l-4 9M7 12h9l2 9H5ZM9 21l.5-4M13 21v-4",
  stats: "M4 20V10M10 20V4M16 20v-7M21 20H3",
  pads: "M7 7h10a5 5 0 0 1 5 5.500l-.5 4a2.500 2.500 0 0 1-4.500 1L15.500 15h-7L7 17.500a2.500 2.500 0 0 1-4.500-1L2 12.500A5 5 0 0 1 7 7ZM8 9.500v3M6.500 11h3M16 10h.01M18 12h.01",
  settings: "M4 7h10M18 7h2M4 17h4M12 17h8M14 4v6M8 14v6",
  overview: "M3 13a9 9 0 1 1 18 0v4H3ZM12 13l4-4",
  cpu: "M7 7h10v10H7zM10 10h4v4h-4zM9 3v4M15 3v4M9 17v4M15 17v4M3 9h4M3 15h4M17 9h4M17 15h4",
  gpu: "M3 6h17v11H3M3 4v17M14 9a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5ZM7 10h2M7 13h2M7 17v3h8v-3",
  memory: "M3 7h18v9H3zM6 16v3M10 16v3M14 16v3M18 16v3M7 10h2v3H7zM11 10h2v3h-2zM15 10h2v3h-2z",
  board: "M4 4h16v16H4zM8 8h5v5H8zM16 8v5M8 16h8",
  drives: "M4 5h16l1 9v5H3v-5ZM3 14h18M7 17h.01M11 17h.01",
  power: "M13 2 4 14h7l-1 8 9-12h-7Z",
  system: "M3 4h18v13H3zM9 21h6M12 17v4",
  bench: "M3 12h4l2-7 4 14 2-7h6",
  shield: "M12 3l8 3v6c0 4.5-3.2 7.700-8 9-4.800-1.3-8-4.500-8-9V6ZM8.5 12l2.5 2.5 4.500-5",
};

function glyph(name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("class", "glyph");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", PATHS[name] ?? "");
  svg.append(path);
  return svg;
}
