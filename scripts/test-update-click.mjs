// Clicks "Update" in a running Prism, as a user would, then waits for one outcome:
// "refused" when Prism must say no, "accepted" when it must close to install.
// Prism must run with --remote-debugging-port=9222 given to its WebView.
const [expected] = process.argv.slice(2);
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(what, seconds, attempt) {
  for (const end = Date.now() + seconds * 1000; Date.now() < end; await pause(300)) {
    const result = await attempt().catch(() => undefined);
    if (result) return result;
  }
  throw new Error(`Timed out: ${what}`);
}

const page = await until("the window", 60, async () => {
  const pages = await (await fetch("http://127.0.0.1:9222/json")).json();
  return pages.find((p) => p.type === "page");
});
const socket = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  socket.onopen = resolve;
  socket.onerror = reject;
});
let closed = false;
socket.onclose = () => (closed = true);

let id = 0;
const run = (expression) =>
  new Promise((resolve, reject) => {
    const request = ++id;
    setTimeout(() => reject(new Error("no answer")), 2000);
    socket.addEventListener("message", ({ data }) => {
      const answer = JSON.parse(data);
      if (answer.id === request) resolve(answer.result.result.value);
    });
    socket.send(JSON.stringify({ id: request, method: "Runtime.evaluate", params: { expression } }));
  });

const notice = () => run(`document.querySelector(".notice")?.innerText`);
console.log("shown:", await until("the notice", 60, notice));
await run(`document.querySelector(".notice button").click()`);

if (expected === "refused") {
  const text = await until("the refusal", 60, async () => {
    const shown = await notice();
    return /not installed|pas été installée/.test(shown) && shown;
  });
  console.log("shown:", text);
} else {
  await until("Prism to close", 60, async () => closed);
  console.log("Prism closed to install the update");
}
process.exit(0);
