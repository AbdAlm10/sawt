// Drives the real settings window of a test build over the DevTools protocol and calls every command.
// usage: bun eval/commands_test.ts      (window opens for a few seconds)
import { spawn } from "bun";
const exe = `${import.meta.dir}/../target/e2e/release/sawt.exe`;
const app = spawn([exe], { env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=9333" }, stderr: "ignore" });
try {
  let page: { webSocketDebuggerUrl: string } | undefined;
  for (let i = 0; i < 60 && !page; i++) {
    await Bun.sleep(250);
    page = await fetch("http://127.0.0.1:9333/json").then((r) => r.json()).then((l) => l.find((p: { type: string }) => p.type === "page"), () => undefined);
  }
  if (!page) throw new Error("no window");
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  let id = 0;
  const run = (expression: string) => new Promise<any>((done, fail) => {
    const me = ++id;
    ws.addEventListener("message", function on(e) {
      const m = JSON.parse(String(e.data));
      if (m.id !== me) return;
      ws.removeEventListener("message", on);
      m.result.exceptionDetails ? fail(m.result.exceptionDetails.exception?.description ?? m.result.exceptionDetails.exception?.value) : done(m.result.result.value);
    });
    ws.send(JSON.stringify({ id: me, method: "Runtime.evaluate", params: { expression, awaitPromise: true, returnByValue: true } }));
  });
  const call = (cmd: string, args = {}) => run(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`);
  await Bun.sleep(1500);
  const show = (k: string, v: unknown) => console.log(k.padEnd(18), JSON.stringify(v)?.slice(0, 420));
  const boot = await call("boot");
  show("boot", { engine: boot.engine, power: boot.power, conflicts: boot.conflicts });
  show("microphones", await call("microphones"));
  const models = await call("models");
  show("models", { active: models.active, devices: models.devices.map((d: any) => d.name), installed: models.rows.filter((r: any) => r.source).map((r: any) => [r.id, r.source]) });
  show("usage, idle", (await call("usage"), await Bun.sleep(1000), await call("usage")));
  show("benchmark", await call("benchmark"));
  show("usage, loaded", (await call("usage"), await Bun.sleep(1000), await call("usage")));
  await call("unload_engine");
  show("after unload", (await call("boot")).engine);
  await run(`window.__p=[];(()=>{const i=window.__TAURI_INTERNALS__;return i.invoke('plugin:event|listen',{event:'download',target:{kind:'Any'},handler:i.transformCallback(e=>window.__p.push(e.payload))})})()`);
  await call("download_model", { id: "audar-flash-q4" });
  await Bun.sleep(9000);
  await call("cancel_download", { id: "audar-flash-q4" });
  await Bun.sleep(1500);
  show("download events", await run("[window.__p.length, window.__p.at(-2), window.__p.at(-1)]"));
  const s = { ...boot.settings, hotkey: "Ctrl+Alt+F11", dictionary: [{ term: "React Query", heard: "" }] };
  show("save_settings", await call("save_settings", { settings: s }));
  show("bad shortcut", await call("save_settings", { settings: { ...s, hotkey: "A" } }));
  show("restored", await call("save_settings", { settings: boot.settings }));
  const h = await call("history", { query: "", limit: 3 });
  show("history", h.map((e: any) => [e.app, e.latencyMs, e.text.slice(0, 40)]));
  show("search ثقافه", (await call("history", { query: "الحمد", limit: 9 })).length);
  show("privacy", await call("privacy"));
  show("denied command", await run(`window.__TAURI_INTERNALS__.invoke('plugin:shell|open',{path:'calc'}).then(()=>'ALLOWED',()=>'refused')`));
  ws.close();
} finally {
  app.kill();
}
