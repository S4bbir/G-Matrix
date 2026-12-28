"use strict";
{
  const $ = (id) => document.getElementById(id);
  const root = document.documentElement;

  // The nine theme colors of the app (src/ui/theme.rs).
  const COLORS = {
    red: [255, 25, 41], orange: [255, 122, 24], yellow: [250, 204, 21], green: [52, 211, 90], teal: [20, 214, 196],
    blue: [56, 132, 255], purple: [156, 92, 255], pink: [255, 72, 164], white: [222, 226, 232],
  };
  const PAGES = {
    home: ["Home", "Every reading in one place: processor, graphics, fans, memory and battery. Switch between Windows, Silent, Performance, Turbo and your own manual modes."],
    fans: ["Fan curves", "All fan curves side by side, with power limits, Dynamic Boost, thermal target and clock offsets. Save several manual modes and switch between them."],
    lighting: ["Lighting", "Choose an effect, speed and color, and see it on the keyboard preview first. Lights can turn off by themselves when you step away."],
    overlay: ["Overlay", "Pick what you see while you play, from a small temperature line to everything at once. Move it, resize it and set its colors."],
    display: ["Display", "Color presets for games, films and reading, with refresh rate and brightness on the same page."],
  };
  let color = "red", page = "home";

  const luminance = (rgb) => {
    const [r, g, b] = rgb.map((v) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const showShot = () => {
    $("shot").src = `site/${page}-${color}.webp`;
    $("shot").alt = `The ${PAGES[page][0]} page of GMatrix`;
  };
  const setColor = (name) => {
    color = name;
    const rgb = COLORS[name];
    root.style.setProperty("--a", `rgb(${rgb})`);
    root.style.setProperty("--deep", `rgb(${rgb.map((v) => Math.round(v * 0.42))})`);
    root.style.setProperty("--on", luminance(rgb) > 0.25 ? "#0d0d0f" : "#fff");
    document.querySelector("[data-pic=laptop]").src = `site/laptop-${name}.webp`;
    showShot();
    for (const b of $("colors").children) b.setAttribute("aria-pressed", b.dataset.name === name);
    try { localStorage.setItem("color", name); } catch { /* Private windows may refuse. */ }
  };
  for (const [name, rgb] of Object.entries(COLORS)) {
    const b = document.createElement("button");
    b.type = "button";
    b.dataset.name = name;
    b.title = name[0].toUpperCase() + name.slice(1);
    b.setAttribute("aria-label", b.title);
    b.style.setProperty("--c", `rgb(${rgb})`);
    b.append(document.createElement("span"));
    b.onclick = () => setColor(name);
    b.onpointerenter = () => { new Image().src = `site/laptop-${name}.webp`; };
    $("colors").append(b);
  }

  const setPage = (name, focus) => {
    page = name;
    showShot();
    $("about").textContent = PAGES[name][1];
    $("panel").setAttribute("aria-labelledby", `tab-${name}`);
    for (const t of $("tabs").children) {
      const on = t.id === `tab-${name}`;
      t.setAttribute("aria-selected", on);
      t.tabIndex = on ? 0 : -1;
      if (on && focus) t.focus();
    }
  };
  const names = Object.keys(PAGES);
  for (const name of names) {
    const t = document.createElement("button");
    t.type = "button";
    t.id = `tab-${name}`;
    t.setAttribute("role", "tab");
    t.setAttribute("aria-controls", "panel");
    t.textContent = PAGES[name][0];
    t.onclick = () => setPage(name);
    t.onkeydown = (e) => {
      const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
      if (!step) return;
      e.preventDefault();
      setPage(names[(names.indexOf(name) + step + names.length) % names.length], true);
    };
    $("tabs").append(t);
  }

  const MODELS = [
    ["strix", "ROG Strix", "Tested on a G16"], ["zephyrus", "ROG Zephyrus", ""], ["flow", "ROG Flow", ""], ["tuf", "TUF Gaming", ""],
    ["proart", "ProArt", ""], ["zenbook", "Zenbook", "Usually no fan curves"], ["vivobook", "Vivobook", ""],
  ];
  $("models").innerHTML = MODELS.map(([file, name, note]) =>
    `<figure><img src="site/model-${file}.webp" width="480" height="394" loading="lazy" alt=""><figcaption>${name}${note && `<small>${note}</small>`}</figcaption></figure>`).join("") +
    `<a class="yours" href="https://github.com/S4bbir/GMatrix/discussions/5"><b>Yours?</b>Tell us your model and what works</a>`;

  // The fan curve. The plot runs from 30 to 100 degrees and 0 to 100 percent.
  const START = [21, 21, 25, 32, 47, 52, 96, 96], FLOOR = [0, 0, 0, 0, 28, 47, 47, 47];
  let speeds = [...START];
  const svg = $("curve"), [L, T, W, H] = [76, 24, 616, 390];
  const x = (t) => L + (t - 30) / 70 * W, y = (s) => T + (1 - s / 100) * H;
  const line = (list) => list.map((s, i) => `${x(30 + i * 10)},${y(s)}`).join(" ");
  const at = (list, t) => {
    const i = Math.min(6, Math.floor((t - 30) / 10)), part = (t - 30 - i * 10) / 10;
    return list[i] + (list[i + 1] - list[i]) * part;
  };
  let grid = "";
  for (let s = 0; s <= 100; s += 20) grid += `<path d="M${L} ${y(s)}h${W}" stroke="#2c2c32"/><text x="${L - 12}" y="${y(s) + 6}" text-anchor="end">${s}%</text>`;
  for (let t = 30; t <= 100; t += 10) grid += `<path d="M${x(t)} ${T}v${H}" stroke="#2c2c32"/>${t % 20 === 10 ? `<text x="${x(t)}" y="${T + H + 36}" text-anchor="middle">${t}°</text>` : ""}`;
  svg.innerHTML = `${grid}<polygon id="fill" fill="var(--a)" fill-opacity=".28"/><polygon fill="var(--a)" fill-opacity=".34" points="${x(70)},${y(0)} ${line(FLOOR).split(" ").slice(4).join(" ")} ${x(100)},${y(0)}"/>
    <path id="now" stroke="var(--a)" stroke-width="3"/><polyline id="line" fill="none" stroke="#f4f4f6" stroke-width="3"/><circle id="dot" r="8" fill="var(--a)" stroke="#f4f4f6" stroke-width="3"/>
    ${START.map((_, i) => `<g class="pt" data-i="${i}" tabindex="0" role="slider" aria-label="Fan speed at ${30 + i * 10} degrees" aria-valuemin="${FLOOR[i]}" aria-valuemax="100"><circle r="30" fill="transparent"/><rect x="-8" y="-8" width="16" height="16" fill="#f4f4f6"/></g>`).join("")}`;
  const points = [...svg.querySelectorAll(".pt")];
  const draw = () => {
    const heat = +$("heat").value, speed = at(speeds, heat);
    svg.querySelector("#line").setAttribute("points", line(speeds));
    svg.querySelector("#fill").setAttribute("points", `${x(30)},${y(0)} ${line(speeds)} ${x(100)},${y(0)}`);
    svg.querySelector("#now").setAttribute("d", `M${x(heat)} ${T}v${H}`);
    svg.querySelector("#dot").setAttribute("cx", x(heat));
    svg.querySelector("#dot").setAttribute("cy", y(speed));
    points.forEach((p, i) => {
      p.setAttribute("transform", `translate(${x(30 + i * 10)} ${y(speeds[i])})`);
      p.setAttribute("aria-valuenow", speeds[i]);
      p.setAttribute("aria-valuetext", `${speeds[i]} percent`);
    });
    $("heat-out").textContent = `${heat}°C`;
    $("speed").textContent = `${Math.round(speed)}%`;
  };
  const setSpeed = (i, s) => { speeds[i] = Math.round(Math.min(100, Math.max(FLOOR[i], s))); draw(); };
  points.forEach((p, i) => {
    p.onpointerdown = (e) => { p.setPointerCapture(e.pointerId); };
    p.onpointermove = (e) => {
      if (!p.hasPointerCapture(e.pointerId)) return;
      const r = svg.getBoundingClientRect();
      setSpeed(i, (1 - ((e.clientY - r.top) * 470 / r.height - T) / H) * 100);
    };
    p.onkeydown = (e) => {
      const step = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1, PageUp: 10, PageDown: -10 }[e.key];
      if (step) { e.preventDefault(); setSpeed(i, speeds[i] + step); }
    };
  });
  $("heat").oninput = draw;
  $("reset").onclick = () => { speeds = [...START]; draw(); };

  let saved = null;
  try { saved = localStorage.getItem("color"); } catch { /* Same as above. */ }
  setPage("home");
  setColor(Object.hasOwn(COLORS, saved ?? "") ? saved : "red");
  draw();
}

// The download buttons name one version, so point them at the newest. If GitHub does not answer,
// they keep the version in the page, which updates itself.
fetch("https://api.github.com/repos/S4bbir/GMatrix/releases/latest")
  .then(answer => answer.ok ? answer.json() : Promise.reject())
  .then(({ tag_name, assets }) => {
    const name = `GMatrix-${tag_name.slice(1)}.exe`;
    if (!/^v\d+\.\d+\.\d+$/.test(tag_name) || !assets.some(asset => asset.name === name)) return;
    for (const button of document.querySelectorAll("[data-download]")) {
      button.href = `https://github.com/S4bbir/GMatrix/releases/download/${tag_name}/${name}`;
    }
  })
  .catch(() => {});
