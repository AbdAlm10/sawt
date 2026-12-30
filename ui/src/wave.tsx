import { useEffect, useRef } from "react";

/** The same shapes as crates/sawt-core/src/wave.rs, drawn on a canvas for previews. */
export const STYLES = ["silk", "pulse", "flow", "nuqta", "kashida"] as const;
export type Style = (typeof STYLES)[number];
type Voice = { history: Float32Array; energy: number; time: number };
type Rgb = [number, number, number];

const at = (h: Float32Array, t: number) => {
  const p = Math.min(1, Math.max(0, t)) * (h.length - 1), i = Math.floor(p), a = h[i]!;
  return a + ((h[i + 1] ?? a) - a) * (p - i);
};
const bell = (t: number) => Math.max(0, Math.sin(Math.PI * t)) ** 1.25;

function draw(g: CanvasRenderingContext2D, style: Style, v: Voice, w: number, h: number, a: Rgb, b: Rgb) {
  const paint = (alpha: number, tint: number) => {
    const k = Math.min(1, tint);
    g.fillStyle = `rgb(${a.map((c, i) => Math.round(c + (b[i]! - c) * k)).join(" ")} / ${alpha})`;
  };
  const polygon = (points: [number, number][]) => {
    g.beginPath();
    for (const [x, y] of points) g.lineTo(x, y);
    g.fill();
  };
  const bar = (x: number, half: number, r: number) => {
    g.beginPath();
    g.roundRect(x - r, -half, r * 2, half * 2, r);
    g.fill();
  };
  const { history, energy, time } = v;
  if (style === "pulse") {
    const n = Math.max(3, Math.floor(w / 7));
    for (let i = 0; i < n; i++) {
      const t = (i + 0.5) / n, s = Math.sin(i * 12.9898) * 43758.547, seed = s - Math.floor(s);
      const l = Math.max(at(history, Math.abs(t - 0.5) * 0.22), energy * 0.35);
      const beat = 0.5 + 0.5 * Math.sin(time * (5 + seed * 6) + seed * Math.PI * 2);
      paint(0.55 + 0.45 * bell(t), Math.abs(t - 0.5) * 1.5);
      bar(t * w, 1.7 + l * (0.22 + 0.78 * bell(t)) * (0.4 + 0.6 * beat) * (h / 2 - 4), 1.7);
    }
  } else if (style === "flow") {
    const n = Math.max(3, Math.floor(w / 5));
    for (let i = 0; i < n; i++) {
      const age = (i + 0.5) / n;
      paint(1 - 0.72 * age, age * 0.8);
      bar(w * (1 - age), 1.2 + at(history, age) ** 1.25 * (h / 2 - 4), 1.2);
    }
  } else if (style === "nuqta") {
    const n = Math.floor(w / 13) | 1;
    for (let i = 0; i < n; i++) {
      const t = (i + 0.5) / n, far = Math.abs(t - 0.5) * 2, x = t * w;
      const r = 1.9 + at(history, far * 0.4) * h * 0.17 * (1 - far * 0.55);
      paint(1 - far * 0.45, far);
      polygon([[x, -r], [x + r, 0], [x, r], [x - r, 0]]);
    }
  } else if (style === "kashida") {
    const up: [number, number][] = [], down: [number, number][] = [];
    for (let i = 0; i <= 96; i++) {
      const t = i / 96, l = at(history, t), ends = Math.min(1, t * 9) * Math.min(1, (1 - t) * 5);
      const y = (Math.sin(t * 24 - time * 9) * 0.75 + Math.sin(t * 10 - time * 5.4) * 0.4) * l * h * 0.27 * ends;
      const half = (0.9 + l * h * 0.065 * ends) * (0.35 + 0.65 * ends);
      up.push([w * (1 - t), y - half]);
      down.push([w * (1 - t), y + half]);
    }
    paint(1, 0);
    polygon([...up, ...down.reverse()]);
  } else {
    const n = 72, l = energy ** 0.6;
    const curve = (t: number, k: number, speed: number, shift: number, amp: number) =>
      (Math.sin(t * k - time * speed + shift) * 0.72 + Math.sin(t * k * 1.9 + time * speed * 0.6 + shift * 2) * 0.28) * l * amp * bell(t) * h * 0.5;
    const steps = Array.from({ length: n + 1 }, (_, i) => i / n), back = [...steps].reverse();
    for (const [k, s, p, twist, amp, alpha, tint] of [[7, 3.1, 0, 1.5, 1, 0.34, 1], [8.6, -2.5, 2.1, 1.25, 0.86, 0.4, 0.45], [10.4, 3.9, 4, 0.9, 0.66, 0.62, 0]] as const) {
      paint(alpha, tint);
      polygon([...steps.map((t): [number, number] => [t * w, curve(t, k, s, p, amp) - 0.5]), ...back.map((t): [number, number] => [t * w, curve(t, k, s, p + twist, amp) + 0.5])]);
    }
    const thread = (t: number, side: number): [number, number] => [t * w, curve(t, 10.4, 3.9, 4, 0.66) + side * (0.35 + 0.55 * Math.min(1, t * 7) * Math.min(1, (1 - t) * 7))];
    paint(1, 0);
    polygon([...steps.map((t) => thread(t, -1)), ...back.map((t) => thread(t, 1))]);
  }
}

/** A believable speech envelope for previews. */
const sample = (t: number) => {
  const syllable = (0.7 + 0.3 * Math.sin(t * 15)) * (0.75 + 0.25 * Math.sin(t * 5.3 + 1));
  const word = Math.sin(t * 2.1) * 0.5 + Math.sin(t * 1.3 + 0.7) * 0.5;
  return Math.min(0.95, Math.max(0, syllable * Math.min(1, Math.max(0, word * 1.4 + 0.8))));
};

const rgb = (hex: string): Rgb => {
  const n = parseInt(hex.trim().slice(1), 16) || 0;
  return [n >> 16, (n >> 8) & 255, n & 255];
};

/** With `level` it follows a real microphone; without, it plays an imaginary voice. */
export function Wave({ style, level, colors, className }: { style: Style; level?: number; colors?: string; className?: string }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const target = useRef(level);
  target.current = level;
  const demo = level === undefined;
  const quiet = level === 0;
  useEffect(() => {
    const c = canvas.current, g = c?.getContext("2d");
    if (!c || !g) return;
    const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
    const css = getComputedStyle(c);
    const accent = rgb(css.getPropertyValue("--accent")), second = rgb(css.getPropertyValue("--second"));
    const v: Voice = { history: new Float32Array(64), energy: 0, time: 0 };
    let last = 0, acc = 0, raf = 0, still = 0, visible = false;
    const step = (dt: number) => {
      const l = target.current ?? sample(v.time + 3);
      v.energy += (l - v.energy) * (1 - Math.exp(-dt * (l > v.energy ? 30 : 9)));
      v.time += dt;
      for (acc += dt * 34; acc >= 1; acc--) { v.history.copyWithin(1, 0); v.history[0] = v.energy; }
    };
    const render = () => {
      const { clientWidth: w, clientHeight: h } = c, r = devicePixelRatio;
      if (c.width !== Math.round(w * r)) { c.width = Math.round(w * r); c.height = Math.round(h * r); }
      g.setTransform(r, 0, 0, r, 0, (h / 2) * r);
      g.clearRect(0, -h, w, h * 2);
      draw(g, style, v, w, h, accent, second);
    };
    const frame = (now: number) => {
      const dt = Math.min(0.1, (now - (last || now)) / 1000);
      last = now;
      step(dt);
      render();
      // A settled line stops animating: an open window should not cost anything either.
      still = target.current === 0 && v.energy < 0.002 ? still + dt : 0;
      raf = visible && still < 2.5 ? requestAnimationFrame(frame) : 0;
    };
    if (calm && demo) {
      for (let i = 0; i < 70; i++) step(0.016);
      render();
      return;
    }
    // Only what is on screen moves.
    const seen = new IntersectionObserver(([e]) => {
      visible = !!e?.isIntersecting;
      if (visible && !raf) { last = 0; raf = requestAnimationFrame(frame); }
    });
    seen.observe(c);
    return () => { seen.disconnect(); cancelAnimationFrame(raf); };
  }, [style, demo, quiet, colors]);
  return <canvas ref={canvas} className={className} aria-hidden />;
}
