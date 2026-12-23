// The app icon of every colour theme, drawn as SVG. The same drawings make the
// window's icon, the logo inside the app and (for `night`) the icon of the
// program itself, src-tauri/icons.

/** A shape turned `count` times around the middle. */
const turned = (count, shape, from = 0) =>
  Array.from({ length: count }, (_, at) => `<g transform="rotate(${from + (at * 360) / count} 256 256)">${shape}</g>`).join("");

/** A four pointed star. */
const star = (x, y, r) =>
  `<path d="M${x} ${y - r}Q${x} ${y} ${x + r} ${y}Q${x} ${y} ${x} ${y + r}Q${x} ${y} ${x - r} ${y}Q${x} ${y} ${x} ${y - r}Z"/>`;

// What stands in the middle. `url(#g)` is the theme's gradient.
const GLYPHS = {
  // The Tabesh sun.
  sun: `<path d="M256 148Q270 148 281 159L353 231Q378 256 353 281L281 353Q256 378 231 353L159 281Q134 256 159 231L231 159Q242 148 256 148Z"/>
    ${turned(4, '<rect x="235" y="52" width="42" height="72" rx="21"/>')}
    ${turned(4, '<rect x="238" y="88" width="36" height="52" rx="18"/>', 45)}`,
  moon: `<path d="M262 92C172 98 100 170 100 260C100 353 176 424 268 424C340 424 402 379 424 314C398 329 370 337 340 337C250 337 180 268 180 180C180 148 190 118 208 96C225 92 244 91 262 92Z"/>
    ${star(330, 150, 46)}${star(400, 238, 30)}`,
  eclipse: `<path fill-rule="evenodd" d="M256 102a154 154 0 1 1 0 308a154 154 0 1 1 0-308ZM240 140a116 116 0 1 0 0 232a116 116 0 1 0 0-232Z"/>
    <circle cx="240" cy="256" r="60"/>${star(398, 114, 52)}`,
  wave: `<circle cx="256" cy="178" r="76"/>
    <g fill="none" stroke="url(#g)" stroke-width="40" stroke-linecap="round">
      <path d="M92 312q41-42 82 0t82 0t82 0t82 0"/>
      <path d="M132 390q31-32 62 0t62 0t62 0t62 0"/>
    </g>`,
  gem: `<path d="M172 108H340L428 208L256 424L84 208Z" stroke="url(#g)" stroke-width="20" stroke-linejoin="round"/>
    <path fill="#fff" opacity=".5" d="M172 118L212 208H96Z"/>
    <path fill="#fff" opacity=".25" d="M212 208L256 118L300 208Z"/>
    <path fill="#000" opacity=".2" d="M300 208H416L256 406Z"/>
    <path fill="#fff" opacity=".14" d="M212 208H300L256 406Z"/>`,
  leaf: `<path d="M416 92C244 88 110 160 110 288C110 320 122 348 140 366C154 290 214 216 316 180C232 232 184 302 170 390C192 404 216 410 240 410C372 410 424 270 416 92Z"/>
    <path fill="none" stroke="url(#g)" stroke-width="34" stroke-linecap="round" d="M106 430Q122 384 170 362"/>`,
  flame: `<path d="M268 70C282 142 396 188 396 298C396 376 334 438 256 438C178 438 116 376 116 300C116 246 142 210 176 184C178 222 196 246 220 252C196 170 222 112 268 70Z"/>
    <path fill="#ffe9a8" d="M258 252C270 298 320 316 320 362C320 398 292 422 256 422C220 422 192 398 192 364C192 320 244 304 258 252Z"/>`,
  flower: `${turned(5, '<path d="M256 244C208 214 180 168 188 128C196 88 232 76 256 104C280 76 316 88 324 128C332 168 304 214 256 244Z"/>')}
    <circle cx="256" cy="256" r="42" fill="#fff"/>`,
  day: `<circle cx="256" cy="256" r="96"/>
    ${turned(8, '<rect x="236" y="62" width="40" height="70" rx="20"/>')}`,
};

/** `glyph`, its gradient, the tile behind it and the rim around it. */
const ICONS = {
  night: ["sun", ["#ffe27a", "#ff7a2f"], ["#1d2140", "#090a12"], ["#ffb25a", "#7c5cff"]],
  black: ["eclipse", ["#a8f4ff", "#1fa9d6"], ["#17181d", "#000000"], ["#3cc8e0", "#15333b"]],
  navy: ["wave", ["#bfe2ff", "#2f86ff"], ["#14294d", "#050c1b"], ["#6fc0ff", "#1b3f8f"]],
  plum: ["gem", ["#eec9ff", "#9b4dff"], ["#2c1640", "#0e0714"], ["#e29bff", "#5b23a8"]],
  forest: ["leaf", ["#c4ff9e", "#22b455"], ["#143222", "#050d09"], ["#8cf08f", "#12603a"]],
  ember: ["flame", ["#ffc14d", "#ff3d1f"], ["#3a170d", "#100604"], ["#ff9c4d", "#8f1f0c"]],
  rose: ["flower", ["#ffc3da", "#ff3f80"], ["#3a1526", "#12060c"], ["#ff9cc0", "#8f1d4d"]],
  daylight: ["day", ["#ffc53d", "#ff7417"], ["#ffffff", "#dfe5f8"], ["#8f9cff", "#4f5fe0"]],
};

/** `#rrggbb` moved towards white (`to` 255) or black (0). */
const shade = (color, to, share) =>
  `#${[1, 3, 5]
    .map((at) => Math.round(parseInt(color.slice(at, at + 2), 16) * (1 - share) + to * share))
    .map((value) => value.toString(16).padStart(2, "0"))
    .join("")}`;

/** The icon of a theme as SVG text; `custom` is the sun in the user's colours. */
function themeIconSvg(theme, background = "#101418", accent = "#7c8cff") {
  const [glyph, [from, to], [top, bottom], [rim, rimEnd]] = ICONS[theme] ?? [
    "sun",
    [shade(accent, 255, 0.5), accent],
    [shade(background, 255, 0.08), background],
    [shade(accent, 255, 0.25), shade(accent, 0, 0.45)],
  ];
  const linear = (id, a, b, more = "") =>
    `<linearGradient id="${id}" ${more}><stop stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient>`;
  const tile = 'x="20" y="20" width="472" height="472" rx="112"';
  return `<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">
<defs>
${linear("b", top, bottom, 'x1="0" y1="0" x2="0" y2="1"')}
${linear("r", rim, rimEnd, 'x1="0" y1="0" x2="1" y2="1"')}
${linear("g", from, to, 'gradientUnits="userSpaceOnUse" x1="150" y1="90" x2="370" y2="430"')}
<radialGradient id="h"><stop stop-color="${to}" stop-opacity=".42"/><stop offset="1" stop-color="${to}" stop-opacity="0"/></radialGradient>
<filter id="s" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="16"/></filter>
<clipPath id="c"><rect ${tile}/></clipPath>
</defs>
<rect ${tile} fill="url(#b)"/>
<g clip-path="url(#c)">
<circle cx="256" cy="256" r="250" fill="url(#h)"/>
<path d="M20 20H492V150Q256 250 20 190Z" fill="#fff" opacity=".055"/>
</g>
<g fill="url(#g)" opacity=".55" filter="url(#s)">${GLYPHS[glyph]}</g>
<g fill="url(#g)">${GLYPHS[glyph]}</g>
<rect ${tile} fill="none" stroke="url(#r)" stroke-width="18"/>
<rect x="33" y="33" width="446" height="446" rx="100" fill="none" stroke="#fff" stroke-opacity=".12" stroke-width="3"/>
</svg>`;
}

/** An address for `<img src>`. */
const themeIcon = (theme, background, accent) =>
  `data:image/svg+xml;charset=utf-8,${encodeURIComponent(themeIconSvg(theme, background, accent))}`;
