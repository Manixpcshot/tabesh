// Small builders shared by the launcher and the in-game cheat menu.

/** Builds an element. Text is always set as text, never parsed as HTML. */
function h(tag, props = {}, ...children) {
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(props)) {
    if (name.startsWith("on")) element.addEventListener(name.slice(2), value);
    else if (name in element && name !== "list") element[name] = value;
    else element.setAttribute(name, value);
  }
  element.append(...children.flat(Infinity).filter((c) => c !== null && c !== undefined && c !== false));
  return element;
}

function switchControl(label, checked, onchange) {
  return h(
    "label",
    { className: "switch" },
    h("input", { type: "checkbox", checked, onchange: (e) => onchange(e.target.checked) }),
    h("span", { className: "track" }),
    h("span", {}, label),
  );
}

/** Names a switch that has no text of its own, for screen readers. */
function named(control, label) {
  control.querySelector("input").setAttribute("aria-label", label);
  return control;
}

function row(label, control, hint) {
  return h(
    "div",
    { className: "row" },
    h("div", {}, h("b", {}, label), hint ? h("p", {}, hint) : null),
    control,
  );
}

function segmented(options, selected, onpick) {
  return h(
    "div",
    { className: "segmented" },
    options.map(([value, label]) =>
      h(
        "button",
        {
          type: "button",
          "aria-pressed": String(value === selected),
          onclick: () => onpick(value),
        },
        label,
      ),
    ),
  );
}
