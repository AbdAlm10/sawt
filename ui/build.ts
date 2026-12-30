import { rm } from "node:fs/promises";

await rm("dist", { recursive: true, force: true });
const r = await Bun.build({
  entrypoints: ["index.html"],
  outdir: "dist",
  minify: true,
  target: "browser",
  define: { "process.env.NODE_ENV": '"production"' },
});
if (!r.success) {
  console.error(r.logs);
  process.exit(1);
}
for (const o of r.outputs) console.log(o.path.split(/[\/]/).pop(), `${(o.size / 1024).toFixed(1)} kB`);
export {};
