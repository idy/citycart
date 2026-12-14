import { chromium } from "playwright";
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { extname, join } from "node:path";

const sdk = process.env.GIZLET_INPUT_SDK;
if (!sdk) throw Error("Set GIZLET_INPUT_SDK or run ./scripts/dev.sh test-web");

const types = { ".html": "text/html", ".css": "text/css", ".js": "text/javascript", ".wasm": "application/wasm", ".data": "application/octet-stream" };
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
  const name = path === "/citycart/" ? "index.html" : /^\/citycart\/([\w.-]+)$/.exec(path)?.[1];
  try {
    if (!name || !types[extname(name)]) throw Error();
    const bytes = await readFile(new URL(`../dist/web/${name}`, import.meta.url));
    res.writeHead(200, { "Content-Type": types[extname(name)], "Access-Control-Allow-Origin": "*" });
    res.end(bytes);
  } catch { res.writeHead(404).end(); }
});
await new Promise(r => server.listen(0, "127.0.0.1", r));
const browser = await chromium.launch({ args: ["--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
try {
  const page = await browser.newPage({ viewport: { width: 560, height: 700 }, hasTouch: true, deviceScaleFactor: 2 });
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  // WebGL errors can leave the screen state intact without throwing in JS.
  page.on("console", message => {
    const text = message.text();
    if (/WebGL:\s*(INVALID_|OUT_OF_MEMORY|CONTEXT_LOST)|CRITICAL shader compile fallback/.test(text)) errors.push(text);
  });
  await page.goto(`http://127.0.0.1:${server.address().port}/citycart/`);
  const screen = name => page.locator(`canvas[data-screen="${name}"]`).waitFor({ timeout: 60_000 });
  const press = async key => { await page.keyboard.down(key); await page.waitForTimeout(260); await page.keyboard.up(key); await page.waitForTimeout(260); };
  await screen("Title");
  await page.locator("canvas").click();
  // Toggle language with Select (KeyO) and verify save persists across reload
  await press("KeyO");
  // Select toggles on release. Wait for the game tick and, in the
  // store, the cross-frame save message before reading storage.
  await page.waitForFunction(() => !!localStorage.getItem("io.github.idy.citycart.save.v1"), null, { timeout: 15_000 });
  await page.reload();
  await screen("Title");
  // Enter Race via A (Space) and verify live 3D gameplay screen boots cleanly
  await press("Space");
  await screen("Race");
  await page.waitForTimeout(800);
  if (errors.length) throw Error("Page errors: " + errors.join("; "));
  console.log("citycart standalone web playtest PASSED");
} finally {
  await browser.close();
  server.close();
}
