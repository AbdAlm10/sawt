// Clicks through the real settings window of a test build and photographs it.
// usage: bun eval/ui_test.ts <output folder>
import { spawn } from "bun";
const out = process.argv[2]!;
const dir = `${import.meta.dir}/../target/e2e/release`;
await Bun.write(`${dir}/data/settings.json`, JSON.stringify({ onboarded: true, hotkey: "Ctrl+Alt+F11" }));
const app = spawn([`${dir}/sawt.exe`], { env: { ...process.env, WEBVIEW2_USER_DATA_FOLDER: `${dir}/data/webview`, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=9333" }, stderr: "ignore" });
try {
  let url: string | undefined;
  for (let i = 0; i < 60 && !url; i++) {
    await Bun.sleep(250);
    url = await fetch("http://127.0.0.1:9333/json").then((r) => r.json()).then((l) => l.find((p: any) => p.type === "page")?.webSocketDebuggerUrl, () => undefined);
  }
  const ws = new WebSocket(url!);
  await new Promise((r) => (ws.onopen = r));
  let id = 0;
  const send = (method: string, params = {}) => new Promise<any>((done) => {
    const me = ++id;
    ws.addEventListener("message", function on(e) {
      const m = JSON.parse(String(e.data));
      if (m.id === me) { ws.removeEventListener("message", on); done(m.result); }
    });
    ws.send(JSON.stringify({ id: me, method, params }));
  });
  const run = async (expression: string) => {
    const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description);
    return r.result.value;
  };
  const shot = async (name: string) => Bun.write(`${out}/${name}.png`, Buffer.from((await send("Page.captureScreenshot", { format: "png" })).data, "base64"));
  const page = (n: number) => run(`document.querySelectorAll('nav button')[${n}].click()`);
  const press = (scope: string, text: string) => run(`(()=>{const b=[...document.querySelectorAll(${JSON.stringify(scope)})].find(b=>b.textContent.includes(${JSON.stringify(text)}));b.click();return b.textContent})()`);
  const saved = async () => JSON.parse(await Bun.file(`${dir}/data/settings.json`).text());
  const key = async (code: string, k: string, vk: number) => { for (const type of ["rawKeyDown", "keyUp"]) await send("Input.dispatchKeyEvent", { type, code, key: k, windowsVirtualKeyCode: vk }); };
  await Bun.sleep(2500);

  await page(4); await Bun.sleep(700);
  await run("document.getElementById('sShortcuts').scrollIntoView()"); await Bun.sleep(300);
  // Assign F8 to submit, then try to give cancel the same key, then Backspace.
  const field = (label: string) => run(`document.querySelector('.key-field[aria-label="${label}"]').click()`);
  await field("خلّص واكتب النص"); await Bun.sleep(150); await key("F8", "F8", 119); await Bun.sleep(300);
  await field("ألغِ التسجيل"); await Bun.sleep(150); await key("F8", "F8", 119); await Bun.sleep(400);
  await shot("keys-conflict");
  await field("ألغِ التسجيل"); await Bun.sleep(150); await key("Backspace", "Backspace", 8); await Bun.sleep(400);
  await field("ألغِ التسجيل"); await Bun.sleep(150); await key("Escape", "Escape", 27); await Bun.sleep(400);
  const s = await saved();
  console.log("keys saved:", s.submitKey, s.cancelKey, "| conflicts now:", await run("[...document.querySelectorAll('.shortcut .bad')].length"));

  await run("document.getElementById('sLook').scrollIntoView()"); await Bun.sleep(1200);
  await shot("look-qashani");
  await press(".swatch", "ورد شامي"); await press(".wave", "نبض"); await Bun.sleep(1500); await shot("look-ward");
  await run(`(()=>{const i=document.querySelector('.swatch input');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(i,'#e8481c');i.dispatchEvent(new Event('input',{bubbles:true}))})()`);
  await Bun.sleep(900); await shot("look-custom");
  const c = await saved();
  console.log("theme saved:", c.palette, c.accent, c.wave);
  await run(`(()=>{const s=document.querySelector('select[aria-label="الوضع"]');Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,'value').set.call(s,'light');s.dispatchEvent(new Event('change',{bubbles:true}))})()`);
  await press(".swatch", "نيلي"); await press(".wave", "حرير"); await Bun.sleep(1500); await shot("look-light");

  // Pause, look, resume, look, cancel - by clicking what a person would click.
  await page(2); await Bun.sleep(900);
  const row = "[...document.querySelectorAll('.model')].find(m=>m.textContent.includes('Flash · Light'))";
  const state = () => run(`(()=>{const m=${row};return [m.querySelector('.progress .note')?.textContent, [...m.querySelectorAll('.model-act button')].map(b=>b.textContent).join(' / ')]})()`);
  const click = (text: string) => run(`[...${row}.querySelectorAll('.model-act button')].find(b=>b.textContent===${JSON.stringify(text)}).click()`);
  await click("تنزيل"); await Bun.sleep(9000);
  console.log("downloading:", await state());
  await click("إيقاف مؤقت"); await Bun.sleep(700);
  const a = await state(); await run(`${row}.scrollIntoView({block:'center'})`); await Bun.sleep(300); await shot("paused"); await Bun.sleep(2500);
  console.log("paused:", a, "| unchanged after 2.5 s:", JSON.stringify(a) === JSON.stringify(await state()));
  await page(0); await Bun.sleep(300); await page(2); await Bun.sleep(900);
  console.log("after leaving and returning:", await state());
  await click("كمّل"); await Bun.sleep(7000);
  console.log("resumed:", await state());
  await click("إلغاء"); await Bun.sleep(200); await click("بينمسح اللي نزل. متأكد؟"); await Bun.sleep(1500);
  console.log("cancelled:", await state());
  ws.close();
} finally {
  app.kill();
}
