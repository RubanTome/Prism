// Drives the window of a running Prism, which must accept --remote-debugging-port.
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

export async function until(what, seconds, attempt) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await pause(300)) {
    const result = await attempt().catch(() => undefined);
    if (result) return result;
  }
  throw new Error(`Timed out: ${what}`);
}

/** Gives a function that runs an expression in the page, and one that tells whether it closed. */
export async function connect(port = 9222) {
  const page = await until("the window", 60, async () => {
    const pages = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
    return pages.find((p) => p.type === "page");
  });
  const socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    socket.onopen = resolve;
    socket.onerror = reject;
  });
  let closed = false;
  socket.onclose = () => (closed = true);

  const waiting = new Map();
  socket.onmessage = ({ data }) => {
    const { id, result } = JSON.parse(data);
    waiting.get(id)?.(result.result.value);
    waiting.delete(id);
  };
  let id = 0;
  const run = (expression) =>
    new Promise((resolve, reject) => {
      waiting.set(++id, resolve);
      setTimeout(() => reject(new Error("no answer")), 2000);
      socket.send(JSON.stringify({ id, method: "Runtime.evaluate", params: { expression } }));
    });
  return { run, closed: () => closed };
}
