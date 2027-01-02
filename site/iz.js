// The trail along the page, the two updates to try, and the wallpaper.
"use strict";
const calm = matchMedia("(prefers-reduced-motion: reduce)");
const NS = "http://www.w3.org/2000/svg";
const path = (d, cls) => {
  const p = document.createElementNS(NS, "path");
  p.setAttribute("d", d);
  if (cls) p.setAttribute("class", cls);
  return p;
};

/* The trail: a bundle of fine lines from the headline to the end of the page.
   The orange one goes as far as the visitor has read. */
{
  const svg = document.getElementById("trail");
  let fox, length = 0, steps = [], shown = 0, wanted = 0, moving = false;

  const draw = () => {
    const w = document.documentElement.clientWidth, h = document.body.offsetHeight;
    svg.replaceChildren();
    svg.setAttribute("viewBox", `0 0 ${w} ${h}`);
    // Each part of the page says at which side the trail passes it. It goes
    // straight down beside the text and changes sides only in between.
    const narrow = w < 900, points = [];
    for (const s of document.querySelectorAll("[data-at]")) {
      const box = s.getBoundingClientRect(), top = box.top + scrollY;
      const style = getComputedStyle(s);
      const x = narrow ? w - 5 : s.dataset.at * w;
      points.push([x, points.length ? top + parseFloat(style.paddingTop) : 0], [x, top + box.height - parseFloat(style.paddingBottom)]);
    }
    points.push([points.at(-1)[0], h]);
    const line = (off) => points.reduce((d, [x, y], i) => {
      if (!i) return `M${x + off} ${y}`;
      const [qx, qy] = points[i - 1], m = (qy + y) / 2;
      return d + (qx === x ? `V${y}` : `C${qx + off} ${m} ${x + off} ${m} ${x + off} ${y}`);
    }, "");
    const many = narrow ? 0 : 11;
    for (let i = -many; i <= many; i++) if (i) svg.append(path(line(i * 8)));
    fox = path(line(0), "fox");
    svg.append(fox);
    length = fox.getTotalLength();
    fox.style.strokeDasharray = length;
    // Which length belongs to which height, so that the tip stays in sight.
    steps = Array.from({ length: 201 }, (_, i) => fox.getPointAtLength((length * i) / 200).y);
    aim();
    if (calm.matches) { shown = length; set(); }
  };
  const set = () => { fox.style.strokeDashoffset = length - shown; };
  const aim = () => {
    const y = scrollY + innerHeight * 0.72;
    let i = steps.findIndex((s) => s > y);
    if (i < 0 || scrollY + innerHeight >= document.body.offsetHeight - 4) i = 200;
    wanted = (length * i) / 200;
    if (!moving && !calm.matches) { moving = true; requestAnimationFrame(go); }
  };
  const go = () => {
    shown += (wanted - shown) * 0.09;
    if (Math.abs(wanted - shown) < 1) { shown = wanted; moving = false; }
    set();
    if (moving) requestAnimationFrame(go);
  };
  draw();
  addEventListener("scroll", aim, { passive: true });
  let size = 0;
  new ResizeObserver(() => {
    const now = document.body.offsetHeight * 10000 + document.documentElement.clientWidth;
    if (now !== size) { size = now; draw(); }
  }).observe(document.body);
}

/* The two updates */
{
  const box = document.getElementById("demo"), run = document.getElementById("run");
  const say = document.getElementById("demo-text"), stops = box.querySelectorAll(".stops circle");
  const rails = box.querySelector(".rails");
  for (let i = 0; i < 9; i++) rails.append(path(`M0 ${226 + i * 9} H1000`));
  const words = [
    "Yeni sistem çalışanın yanında hazırlanıyor. Hiçbir şey kapanmadı.",
    "Bilgisayar yeni sistemle bir kez açılıyor.",
    "Açılış denetleniyor: servisler ayakta mı, giriş ekranı geldi mi?",
  ];
  const ends = {
    good: "Sağlıklı açıldı, artık sisteminiz bu. Eskisi yine de saklanır.",
    bad: "Denetimden geçemedi. Bilgisayar yeniden başladı ve eski sisteminiz olduğu yerden sürüyor.",
  };
  let turn = 0;
  const play = (kind, time) => {
    const mine = ++turn, way = document.getElementById("way-" + kind);
    const length = way.getTotalLength();
    run.setAttribute("d", way.getAttribute("d"));
    run.style.strokeDasharray = length;
    stops.forEach((s) => s.classList.remove("on", "bad"));
    let passed = -1, began;
    const reach = (i) => {
      for (let n = passed + 1; n <= i; n++) stops[n].classList.add(kind === "bad" && n === 2 ? "bad" : "on");
      if (i > passed) { passed = i; say.textContent = words[i]; }
    };
    const end = () => { run.style.strokeDashoffset = 0; reach(2); say.textContent = ends[kind]; };
    if (calm.matches) return end();
    const step = (now) => {
      if (mine !== turn) return;
      began ??= now;
      const at = Math.min(1, (now - began) / time) * length;
      run.style.strokeDashoffset = length - at;
      const x = way.getPointAtLength(at).x;
      if (at >= length) return end();
      reach([300, 520, 700].filter((s) => x >= s).length - 1);
      if (kind === "bad" && x > 780) say.textContent = "Denetimden geçemedi, geri dönülüyor.";
      requestAnimationFrame(step);
    };
    say.textContent = "Güncelleme bulundu.";
    requestAnimationFrame(step);
  };
  box.addEventListener("click", (e) => {
    const kind = e.target.dataset.kind;
    if (kind) play(kind, kind === "good" ? 5200 : 6400);
  });
  // Shows itself once to whoever gets here. Under five seconds: nobody could stop it.
  const seen = new IntersectionObserver(([e]) => {
    if (!e.isIntersecting) return;
    seen.disconnect();
    if (!turn) play("bad", 4600);
  }, { threshold: 0.7 });
  if (!calm.matches) seen.observe(box);
}

/* The wallpaper, with the formulas of rust/crates/style/src/paper.rs */
{
  const COLORS = [["Mavi", 0x146bc0], ["Turkuaz", 0x0e8a8a], ["Yeşil", 0x2e7d46], ["Zeytin", 0x8a8f1f], ["Kehribar", 0xc98a12],
    ["Tilki", 0xd8572a], ["Nar", 0xc2374b], ["Fuşya", 0xb0388f], ["Mor", 0x7350c4], ["Arduvaz", 0x5b6b7b]];
  const canvas = document.getElementById("paper"), c = canvas.getContext("2d");
  const WIDE = 16, HIGH = 7, STEPS = 96;
  const mix = (a, b, t) => [16, 8, 0].reduce((all, s) => (all << 8) | Math.round(((a >> s) & 255) + (((b >> s) & 255) - ((a >> s) & 255)) * t), 0);
  const css = (n) => "#" + n.toString(16).padStart(6, "0");
  const along = Array.from({ length: STEPS + 1 }, (_, i) => i / STEPS);
  const forms = {
    trail: (ground, color, faint) => Array.from({ length: 23 }, (_, n) => {
      const a = 5.0 + n * 0.079, b = 0.5 + n ** 1.25 * 0.11, x1 = WIDE * (0.3 + n * 0.006), x2 = WIDE * (0.61 - n * 0.003);
      const points = along.map((t) => {
        const k = [(1 - t) ** 3, 3 * t * (1 - t) ** 2, 3 * t * t * (1 - t), t ** 3];
        return [k[1] * x1 + k[2] * x2 + k[3] * WIDE, a * (k[0] + k[1]) + b * (k[2] + k[3])];
      });
      return { points, color: n === 8 ? color : faint, strong: n === 8 };
    }),
    rings: (ground, color, faint) => Array.from({ length: 24 }, (_, i) => {
      const r = 0.5 + i * 0.5;
      const points = along.map((t) => {
        const w = t * Math.PI * 2, g = 1 + 0.1 * Math.sin(2 * w + 0.6) + 0.05 * Math.cos(3 * w + 1.9);
        return [11.6 + r * g * Math.cos(w), 4.6 + r * g * 0.9 * Math.sin(w)];
      });
      return { points, color: i === 7 ? color : faint, strong: i === 7 };
    }),
    hills: (ground, color) => Array.from({ length: 6 }, (_, n) => ({
      points: along.map((t) => {
        const x = t * WIDE;
        return [x, 2.5 + n * 0.78 - 0.75 * Math.sin(x * 0.42 + n * 1.7) - 0.28 * Math.cos(x * 0.95 + n * 2.9)];
      }),
      color: mix(ground, color, 0.1 + 0.13 * n), filled: true,
    })),
  };
  let form = "trail", color = COLORS[0][1], dark = !matchMedia("(prefers-color-scheme: light)").matches, turn = 0;
  const paint = (shown) => {
    const k = canvas.width / WIDE;
    const ground = dark ? mix(color, 0x111922, 0.9) : mix(color, 0xf4f7fa, 0.9);
    const faint = mix(ground, color, dark ? 0.34 : 0.3);
    c.fillStyle = css(ground);
    c.fillRect(0, 0, canvas.width, canvas.height);
    c.lineJoin = c.lineCap = "round";
    for (const l of forms[form](ground, color, faint)) {
      c.beginPath();
      const many = l.filled ? l.points.length : Math.max(2, Math.ceil(l.points.length * shown));
      const rise = l.filled ? (1 - shown) * HIGH * 0.5 : 0;
      for (const [x, y] of l.points.slice(0, many)) c.lineTo(x * k, (y + rise) * k);
      if (l.filled) {
        c.lineTo(canvas.width, canvas.height); c.lineTo(0, canvas.height);
        c.fillStyle = css(l.color); c.fill();
      } else {
        c.lineWidth = l.strong ? 6 : 1.8; c.strokeStyle = css(l.color); c.stroke();
      }
    }
  };
  const draw = (move) => {
    const mine = ++turn;
    if (!move || calm.matches) return paint(1);
    let began;
    const step = (now) => {
      if (mine !== turn) return;
      began ??= now;
      const t = Math.min(1, (now - began) / 900);
      paint(1 - (1 - t) ** 3);
      if (t < 1) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  };
  const press = (group, one) => group.forEach((b) => b.setAttribute("aria-pressed", b === one));
  const swatches = COLORS.map(([name, value]) => {
    const b = document.createElement("button");
    b.type = "button"; b.title = name; b.setAttribute("aria-label", name);
    b.style.setProperty("--c", css(value));
    b.addEventListener("click", () => { color = value; press(swatches, b); draw(false); });
    return b;
  });
  document.querySelector(".swatches").append(...swatches);
  press(swatches, swatches[0]);
  const shapes = [...document.querySelectorAll("[data-form]")];
  shapes.forEach((b) => b.addEventListener("click", () => { form = b.dataset.form; press(shapes, b); draw(true); }));
  const tone = document.getElementById("tone");
  tone.setAttribute("aria-pressed", dark);
  tone.addEventListener("click", () => { dark = !dark; tone.setAttribute("aria-pressed", dark); draw(false); });
  draw(false);
}

/* What the modem sees when somebody comes back */
{
  const box = document.getElementById("modem"), rows = [...box.querySelectorAll("tbody tr")];
  const verdict = box.querySelector(".verdict"), ways = [...box.querySelectorAll("[data-way]")];
  const first = rows.map((r) => r.cells[1].textContent), HEX = "0123456789abcdef";
  const other = (text) => text.replace(/[0-9a-f]/g, () => HEX[Math.floor(Math.random() * 16)]);
  const fresh = [
    // Second digit 2, 6, a or e: an address that was made up, as the system does it.
    () => other(first[0]).replace(/^(.)./, (_, a) => a + "26ae"[Math.floor(Math.random() * 4)]),
    () => "fe80" + other(first[1].slice(4)),
    () => "0004" + other(first[2].slice(4)),
  ];
  let turn = 0;
  const show = (way) => {
    const mine = ++turn, apart = way === "new";
    ways.forEach((b) => b.setAttribute("aria-pressed", b.dataset.way === way));
    const ends = rows.map((_, i) => {
      if (i === 3) return apart ? ["verilmedi", "verilmedi"] : [first[3], first[3]];
      return [first[i], apart ? fresh[i]() : first[i]];
    });
    rows.forEach((r, i) => {
      r.classList.toggle("apart", apart);
      r.cells[1].textContent = ends[i][0];
    });
    verdict.textContent = apart ? "Modem: yeni bir cihaz geldi." : "Modem: bu cihaz daha önce gelmişti.";
    const until = performance.now() + (calm.matches ? 0 : 450);
    const step = (now) => {
      if (mine !== turn) return;
      const done = now >= until;
      rows.forEach((r, i) => { r.cells[3].textContent = done || i === 3 ? ends[i][1] : other(ends[i][1]); });
      if (!done) setTimeout(() => requestAnimationFrame(step), 50);
    };
    requestAnimationFrame(step);
  };
  ways.forEach((b) => b.addEventListener("click", () => show(b.dataset.way)));
}

/* The programs and their windows */
{
  const tabs = [...document.querySelectorAll('[role="tab"]')], panels = [...document.querySelectorAll('[role="tabpanel"]')];
  const choose = (n, focus) => {
    tabs.forEach((t, i) => {
      t.setAttribute("aria-selected", i === n);
      t.tabIndex = i === n ? 0 : -1;
      panels[i].hidden = i !== n;
    });
    const list = tabs[n].parentElement;
    list.scrollTo({ left: tabs[n].offsetLeft - list.offsetLeft - 40, behavior: calm.matches ? "auto" : "smooth" });
    if (focus) tabs[n].focus({ preventScroll: true });
  };
  tabs.forEach((t, i) => {
    t.addEventListener("click", () => choose(i));
    t.addEventListener("keydown", (e) => {
      const last = tabs.length - 1;
      const to = { ArrowDown: i + 1, ArrowRight: i + 1, ArrowUp: i - 1, ArrowLeft: i - 1, Home: 0, End: last }[e.key];
      if (to === undefined) return;
      e.preventDefault();
      choose(to < 0 ? last : to > last ? 0 : to, true);
    });
  });
}

/* Is the download whole? The file is read here and goes nowhere. */
{
  const KNOWN = {
    "0405b84610f0c120dbb84abd38d66ae1e6d47fe56b0c7c4ee3c213c5f7ff4f42": "0.6.0",
    "3b189486c40fc88940a652d18d376d7d6da427342cb80c7097d677176d9bb4b6": "0.5.1",
    "dcddac833e2838ae29e4d1452d1ada8c3e31b4d38ce956cd419742e4527ff683": "0.5.0",
    "51c6de14ce7b72694db6e3c45540ecabb324fb4220bd4e6eeaefa619eecde6e3": "0.4.0",
    d8e49fd1aae1ebf5c4525989e4732b78d91cb2eb4b2b805f9eebd6a1911c66a9: "0.3.0",
    "936bab4d191949dc5fc15809c859f7bc54acb9021fc8917ab8fc6a309ab344a6": "0.2.1",
    "139166a821845f8e7bed787cb4f78dab822ed82eb400d3a25921a185ebe2d9eb": "0.2.0",
  };
  const NEWEST = "0.6.0", SIZES = { 1338769408: true, 1329397760: true, 1329332224: true, 1328873472: true, 1309999104: true, 1276837888: true };
  const box = document.getElementById("check"), input = box.querySelector("input");
  const bar = box.querySelector("progress"), verdict = box.querySelector(".verdict");
  let worker;
  const say = (text) => { bar.hidden = true; verdict.textContent = text; };
  const look = (file) => {
    if (!file) return;
    worker?.terminate();
    if (!SIZES[file.size]) {
      const [n, unit] = file.size >= 1e9 ? [file.size / 1e9, "GB"] : file.size >= 1e6 ? [file.size / 1e6, "MB"] : [file.size, "bayt"];
      const size = `${n.toLocaleString("tr", { maximumFractionDigits: 2 })} ${unit}`;
      return say(`Bu, FoxAI OS 45'in bir ISO'su değil ya da yarım inmiş (${size}). Yeniden indirin.`);
    }
    worker = new Worker("sha256.js");
    bar.hidden = false; bar.value = 0;
    verdict.textContent = "Dosya okunuyor.";
    worker.onerror = () => say("Tarayıcınız bu hesabı yapamadı. Aşağıdaki komutu kullanın.");
    worker.onmessage = ({ data }) => {
      if (data.part !== undefined) { bar.value = data.part; return; }
      worker.terminate();
      if (data.failed) return say("Dosya okunamadı. Yerinden kaldırılmış olabilir, yeniden seçin.");
      const found = KNOWN[data.sum];
      if (!found) return say("Dosya bozuk. Kurmayın, yeniden indirin.");
      say(found === NEWEST ? `Sağlam. Bu, FoxAI OS 45 ${found}.` : `Sağlam, ama eski: FoxAI OS 45 ${found}. Yenisi ${NEWEST}.`);
    };
    worker.postMessage(file);
  };
  input.addEventListener("change", () => { look(input.files[0]); input.value = ""; });
  // A file dropped beside the box would otherwise replace the page.
  for (const kind of ["dragover", "drop"]) addEventListener(kind, (e) => e.preventDefault());
  box.addEventListener("dragover", () => box.classList.add("over"));
  box.addEventListener("dragleave", () => box.classList.remove("over"));
  box.addEventListener("drop", (e) => { box.classList.remove("over"); look(e.dataTransfer.files[0]); });
}

/* A link to a question opens it */
{
  const open = () => { const d = document.getElementById(location.hash.slice(1)); if (d?.tagName === "DETAILS") d.open = true; };
  addEventListener("hashchange", open);
  open();
}
