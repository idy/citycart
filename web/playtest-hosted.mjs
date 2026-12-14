import { chromium } from "playwright";
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { extname, join } from "node:path";

const sdk = process.env.GIZLET_INPUT_SDK;
if (!sdk) throw Error("Set GIZLET_INPUT_SDK or run ./scripts/dev.sh test-web");

const types = { ".html": "text/html", ".css": "text/css", ".js": "text/javascript", ".wasm": "application/wasm", ".data": "application/octet-stream" };
const HOST = `<!doctype html><meta charset="utf-8"><title>player</title>
<style>html,body{margin:0;height:100%;background:#000}iframe{width:100%;height:100%;border:0;display:block}</style>
<script type="importmap">{ "imports": { "gizlet-input": "/sdk/input/1.js" } }</script>
<iframe id="game" sandbox="allow-scripts" allow="autoplay" tabindex="-1"></iframe>
<script type="module">
  import { connectFrame } from "gizlet-input";
  const iframe = document.getElementById("game");
  window.saved = {};
  window.host = connectFrame(iframe, { storage: { load: () => window.saved, save: (k, v) => { if (v === null) delete window.saved[k]; else window.saved[k] = v; } } });
  iframe.src = new URL("/citycart/", location.href.replace("127.0.0.1", "localhost")).href;
  window.addEventListener("blur", () => setTimeout(() => {
    if (document.activeElement === iframe) {
      iframe.blur();
      window.focus();
    }
  }, 0));
</script>`;

const server = createServer(async (req, res) => {
  const path = new URL(req.url, "http://localhost").pathname;
  const sdkFile = /^\/sdk\/input\/(?:\d+\.\d+\.\d+\/)?([\w.-]+\.js)$/.exec(path)?.[1];
  if (sdkFile) {
    try {
      const body = await readFile(join(sdk, sdkFile === "1.js" ? "index.js" : sdkFile));
      res.writeHead(200, { "Content-Type": "text/javascript", "Access-Control-Allow-Origin": "*" });
      return res.end(body);
    } catch { return res.writeHead(404).end(); }
  }
  if (path === "/host.html") {
    res.writeHead(200, { "Content-Type": "text/html" });
    return res.end(HOST);
  }
  const name = path === "/citycart/" ? "index.html" : /^\/citycart\/([\w.-]+)$/.exec(path)?.[1];
  try {
    if (!name || !types[extname(name)]) throw Error();
    let bytes = await readFile(new URL(`../dist/web/${name}`, import.meta.url));
    if (name === "index.html") bytes = Buffer.from(bytes.toString().replace(/"gizlet-input": "[^"]*"/, '"gizlet-input": "/sdk/input/1.js"'));
    const headers = { "Content-Type": types[extname(name)], "Access-Control-Allow-Origin": "*" };
    const self = `http://${req.headers.host}`;
    if (name.endsWith(".html")) headers["Content-Security-Policy"] = `sandbox allow-scripts allow-pointer-lock; default-src ${self} data: blob:; script-src ${self} blob: 'unsafe-inline' 'unsafe-eval' 'wasm-unsafe-eval'; style-src ${self} 'unsafe-inline'; base-uri 'none'; form-action 'none'`;
    res.writeHead(200, headers);
    res.end(bytes);
  } catch { res.writeHead(404).end(); }
});
await new Promise(r => server.listen(0, "127.0.0.1", r));
const port = server.address().port;
const browser = await chromium.launch({ args: ["--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
try {
  const page = await browser.newPage({ viewport: { width: 1024, height: 576 } });
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  // WebGL errors can leave the screen state intact without throwing in JS.
  page.on("console", message => {
    const text = message.text();
    if (/WebGL:\s*(INVALID_|OUT_OF_MEMORY|CONTEXT_LOST)|CRITICAL shader compile fallback/.test(text)) errors.push(text);
  });
  // Keep the iframe cold. Playwright evaluate() itself can grant activation
  // and accidentally make the released game's silent introduction pass.
  await page.addInitScript(() => {
    if (parent === self) return;
    let wasBlocked = false;
    const timer = setInterval(() => {
      const button = document.querySelector("#enable-sound");
      const state = window.miniaudio?.devices?.find(device => device?.webaudio)?.webaudio.state;
      if (!wasBlocked && button?.hidden && state === "suspended" && !navigator.userActivation.hasBeenActive) {
        wasBlocked = true;
        console.info("citycart audio blocked before activation");
      } else if (wasBlocked && button?.hidden && state === "running") {
        console.info("citycart audio running after activation");
        clearInterval(timer);
      }
    }, 50);
  });
  const audioBlocked = page.waitForEvent("console", { predicate: message => message.text() === "citycart audio blocked before activation", timeout: 60_000 });
  await Promise.all([page.goto(`http://127.0.0.1:${port}/host.html`), audioBlocked]);
  const game = page.frameLocator("#game");
  const screen = name => game.locator(`canvas[data-screen="${name}"]`).waitFor({ timeout: 60_000 });
  const press = async key => { await page.keyboard.down(key); await page.waitForTimeout(260); await page.keyboard.up(key); await page.waitForTimeout(260); };
  await screen("Title");
  if (await game.locator("html.hosted").count() !== 1) throw Error("Page did not detect hosted player");
  const audioRunning = page.waitForEvent("console", { predicate: message => message.text() === "citycart audio running after activation", timeout: 15_000 });
  await Promise.all([press("KeyO"), audioRunning]);
  // Select toggles on release. Wait for the game tick and, in the
  // store, the cross-frame save message before reading storage.
  await page.waitForFunction(() => !!window.saved["io.github.idy.citycart.save.v1"], null, { timeout: 15_000 });
  await press("Space");
  await screen("Race");
  await page.waitForTimeout(600);
  if (errors.length) throw Error("Hosted errors: " + errors.join("; "));
  console.log("citycart hosted sandbox web playtest PASSED");
} finally {
  await browser.close();
  server.close();
}
