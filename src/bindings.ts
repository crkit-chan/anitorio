export function new_data_view(...args: ConstructorParameters<DataViewConstructor>): DataView {
  return new DataView(...args);
}
export function perf_now(): number {
  return performance.now();
}

const js_yield_channel = new MessageChannel();
const js_yield_port: MessagePort = js_yield_channel.port2;
const js_yield_q: (() => void)[] = [];

js_yield_channel.port1.onmessage = () => js_yield_q.shift()?.();

export function js_yield(): Promise<void> {
  return new Promise<void>((res) => {
    js_yield_q.push(res);
    js_yield_port.postMessage(null);
  });
}

const log_custom_timed_STYLES_FN = Object.freeze([
  "font-size:1.5rem;color:#DCDCAA;font-weight:900;",
  "font-size:1.5rem;color:#FFD700;",
  "font-size:1.5rem;color:#8B949E;",
  "font-size:1.5rem;color:#B5CEA8;",
  "font-size:1.5rem;color:#8B949E;",
  "font-size:1.5rem;color:#B5CEA8;",
  "font-size:1.5rem;color:#8B949E;",
  "font-size:1.0rem;color:#569CD6;text-decoration:underline;",
]);
const log_custom_timed_STYLES_NON_FN = Object.freeze([
  "font-size:1.5rem;color:#C9D1D9CC;",
  "font-size:1.5rem;color:#A5D6FF;font-weight:900;",
  "font-size:1.5rem;color:#C9D1D9CC;",
  "font-size:1.5rem;color:#8B949E;",
  "font-size:1.5rem;color:#B5CEA8;",
  "font-size:1.5rem;color:#8B949E;",
  "font-size:1.5rem;color:#B5CEA8;",
  "font-size:1.5rem;color:#8B949E;",
  "font-size:1.0rem;color:#569CD6;text-decoration:underline;",
]);

export function log_custom_timed(name: string, delta: number, file: string, line: number, isFn = false) {
  const suffix = `%c:%c ${Math.floor(delta)}%c.%c${(delta % 1).toFixed(2).slice(2)}%c ms%c\n${file}:${line}`;
  requestAnimationFrame(() => {
    setTimeout(() => {
      if (isFn) {
        console.log(`%c${name}%c()${suffix}`, ...log_custom_timed_STYLES_FN);
      } else {
        console.log(`%c"%c${name}%c"${suffix}`, ...log_custom_timed_STYLES_NON_FN);
      }
    });
  });
}
