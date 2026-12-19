// Run with Node alone, from any directory.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const read = name => readFileSync(new URL("../web/" + name, import.meta.url), "utf8");
const html = read("index.html").replace(/<!--[\s\S]*?-->/g, "");
const css = read("styles.css").replace(/\/\*[\s\S]*?\*\//g, "");
const js = read("app.js");
const values = (source, pattern) => [...source.matchAll(pattern)].map(m => m[1]);
const ids = values(html, /\sid\s*=\s*["']([^"']+)["']/gi);
const unique = new Set(ids);
const views = values(js.match(/const VIEW_META = \{([\s\S]*?)\n  \};/)[1], /^    (\w+):/gm);

test("JS bindings, selectors and generated panel IDs", t => {
  const needed = new Set(values(js, /(?:\$|\bgetElementById)\(\s*["'`]([\w:-]+)["'`]\s*\)/g));
  const selectors = values(js, /(?:querySelector(?:All)?|closest|matches)\(\s*["'`](.*?)["'`]\s*\)/g);
  for (const selector of selectors) {
    for (const id of values(selector, /#([\w-]+)/g)) needed.add(id);
  }
  for (const view of views) needed.add("view-" + view);
  const generated = new Set(values(js, /(?:\.id\s*=\s*|\sid=)["'`]([\w:-]+)["'`]/g));
  assert.ok(needed.size >= 286, "Unexpected loss of JS bindings");
  assert.deepEqual([...needed].filter(id => !unique.has(id) && !generated.has(id)), []);
  t.diagnostic(needed.size + " unique JS references resolved");
});

test("Unique HTML IDs and valid navigation targets", t => {
  assert.deepEqual(ids.filter((id, i) => ids.indexOf(id) !== i), []);
  for (const view of ["deck", "overview", "remote", "ai", "monitor", "devices", "continuity"]) {
    assert.ok(views.includes(view) && html.includes('data-view="' + view + '"'), view);
  }
  for (const id of values(html, /aria-(?:controls|labelledby)="([^"]+)"/g).flatMap(s => s.split(/\s+/))) {
    assert.ok(unique.has(id), id);
  }
  t.diagnostic(ids.length + " HTML IDs, " + views.length + " panels");
});

test("Arabic RTL, responsive viewport and local assets only", () => {
  assert.match(html, /<html\b(?=[^>]*\blang="ar")(?=[^>]*\bdir="rtl")/i);
  assert.match(html, /<meta\s+name="viewport"[^>]+width=device-width/i);
  const urls = [
    ...values(html, /<(?:script|link|img|source|audio|video|iframe|use)\b[^>]*?\s(?:src|href)=["']([^"']+)/gi),
    ...values(css + html, /(?:url\(\s*|@import\s+)["']?([^"')\s]+)/gi),
    ...JSON.parse(read("manifest.json")).icons.map(icon => icon.src)
  ];
  for (const url of urls) {
    assert.doesNotMatch(url, /^(?:https?:)?\/\//i);
    if (!/^(?:data:|#)/.test(url)) assert.ok(read(url.split("?")[0].replace(/^\//, "")).length);
  }
});

test("Balanced CSS, two palettes, tablet, phone and reduced motion", () => {
  let depth = 0;
  for (const char of css.replace(/"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'/g, "")) {
    if (char === "{") depth++;
    if (char === "}") assert.ok(--depth >= 0, "Unexpected closing brace");
  }
  assert.equal(depth, 0);
  assert.match(css, /:root\s*,\s*\[data-theme="dark"\]/);
  for (const theme of ["dark", "light"]) {
    const palette = css.split('[data-theme="' + theme + '"] {')[1].split("}")[0];
    for (const token of ["bg", "surface", "raised", "text-primary", "accent"]) {
      assert.ok(palette.includes("--" + token + ":"), token);
    }
  }
  assert.match(css, /@media\s*\(max-width:\s*980px\)/);
  assert.match(css, /@media\s*\(max-width:\s*7\d\dpx\)/);
  assert.match(css, /@media\s*\(prefers-reduced-motion:\s*reduce\)/);
});

test("Touch targets for navigation, controls and deck", () => {
  const rules = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)];
  for (const selector of [".btn", ".btn-icon", ".nav-item", ".mobile-nav-btn", ".seg-btn", ".deck-filter-btn", ".deck-tile", ".transport .btn"]) {
    const minimum = [".deck-tile", ".transport .btn"].includes(selector) ? 52 : 44;
    const heights = rules.filter(([, names]) => names.split(",").some(n => n.trim() === selector))
      .flatMap(([, , body]) => values(body, /min-height:\s*(\d+)px/g)).map(Number);
    assert.ok(heights.length && heights.every(h => h >= minimum), selector + " " + heights);
  }
});

test("Class and data selectors have static or generated markup", () => {
  const markup = html + "\n" + js;
  const classes = new Set(values(markup, /(?:\bclass=|\.className\s*=\s*)["'`]([^"'`]+)["'`]/g)
    .flatMap(value => value.split(/\s+/)));
  const attributes = new Set(values(markup, /\s(data-[\w-]+)=/g));
  for (const selector of values(js, /(?:querySelector(?:All)?|closest)\(\s*["'`](.*?)["'`]\s*\)/g)) {
    for (const name of values(selector, /\.([\w-]+)/g)) assert.ok(classes.has(name), selector);
    for (const name of values(selector, /\[(data-[\w-]+)/g)) assert.ok(attributes.has(name), selector);
  }
});

const paletteFor = theme => css.split('[data-theme="' + theme + '"] {')[1].split("}")[0];
test("Glass layers, safe fallbacks and motion budget", () => {
  for (const theme of ["dark", "light"]) {
    const palette = paletteFor(theme);
    for (const color of ["#0A66FF", "#2E8BFF", "#E61E2A", "#F59E0B",
      ...(theme === "dark" ? ["#06080D", "#FFFFFF", "#E2E8F0", "#B8C5D9", "#10B981"]
        : ["#F5F7FB", "#070A12", "#1E293B", "#059669"])]) {
      assert.ok(palette.includes(color), theme + " missing " + color);
    }
  }
  assert.match(css, /radial-gradient\(/);
  assert.match(css, /backdrop-filter:\s*blur\(12px\) saturate\(160%\)/);
  assert.match(css, /@supports not \(backdrop-filter: blur\(1px\)\)[^{]*\{[^}]*var\(--solid\)/);
  assert.match(css, /@media \(prefers-reduced-transparency: reduce\)[\s\S]*?backdrop-filter:\s*none/);
  assert.match(css, /contain:\s*layout style/);
  for (const radius of values(css, /blur\(([^)]+)\)/g)) {
    assert.match(radius, /^[\d.]+px$/);
    assert.ok(parseFloat(radius) <= 14, radius);
  }
  const allowed = [".content-header", ".sidebar", ".mobile-nav", ".overlay-card", "#providersDialog"];
  for (const [, names, body] of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    if (/backdrop-filter:\s*blur/.test(body)) {
      for (const name of names.split(",")) assert.ok(allowed.includes(name.trim()), name);
    }
  }
  for (const rule of values(css, /\btransition:\s*([^;]+)/g)) {
    if (/^none\b/.test(rule)) continue;
    for (const part of rule.split(",")) {
      const match = part.trim().match(/^(transform|opacity|background-color|border-color) (\d+)ms\b/);
      assert.ok(match && +match[2] >= 120 && +match[2] <= 180, part);
    }
  }
});

// Composite translucent layers in sRGB before computing WCAG relative luminance.
function rgb(value) {
  if (value.startsWith("#")) return value.slice(1).match(/../g).map(hex => parseInt(hex, 16));
  return value.match(/[\d.]+/g).map(Number);
}
function over([r, g, b, alpha = 1], under) {
  return [r, g, b].map((channel, i) => alpha * channel + (1 - alpha) * under[i]);
}
function luminance(color) {
  const [r, g, b] = color.map(channel => {
    const c = channel / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
test("AAA titles and action labels, AA secondary text over glass", t => {
  const shared = css.split(":root {")[1].split("}")[0];
  const sheen = rgb(shared.match(/--sheen:.*?(rgba\([^)]+\))/)[1]);
  for (const theme of ["dark", "light"]) {
    const tokens = Object.fromEntries([...(shared + paletteFor(theme)).matchAll(
      /--([\w-]+):\s*(#[\da-f]{6}|rgba\([^)]+\));/gi
    )].map(([, key, value]) => [key, rgb(value)]));
    const results = { 7: [], 4.5: [] };
    function check(text, surface, minimum) {
      const a = luminance(tokens[text]), b = luminance(surface);
      const ratio = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
      assert.ok(ratio >= minimum, [theme, text, surface, ratio].join(" "));
      results[minimum].push(ratio);
    }
    for (const glow of ["blue-glow", "red-glow"]) {
      const background = over(tokens[glow], tokens.bg);
      const glass = ["surface", "raised"].map(key => over(sheen, over(tokens[key], background)));
      for (const surface of [background, ...glass]) {
        check("text-primary", surface, 7);
        check("text-body", surface, 7);
        check("text-secondary", surface, 4.5);
      }
    }
    for (const key of ["blue-core", "red-core"]) check("on-accent", tokens[key], 7);
    check("accent-ink", tokens["surface-selected"], 7);
    check("black", tokens["tint-yellow"], 7);
    for (const key of ["danger", "ok", "warning"]) check(key, tokens[key + "-bg"], 4.5);
    for (const [target, ratios] of Object.entries(results)) {
      t.diagnostic(theme + " target " + target + ", minimum " + Math.min(...ratios).toFixed(2));
    }
  }
});

test("Phone pairing opens the devices panel from both navigation layouts", () => {
  for (const layout of ["sidebar-nav", "mobile-nav"]) {
    const nav = html.split('<nav class="' + layout + '"')[1].split("</nav>")[0];
    assert.match(nav, /<button\b(?=[^>]*data-view="devices")(?=[^>]*aria-controls="view-devices")[^>]*>/);
  }
});
