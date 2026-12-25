// Clicks "Update" in a running Prism, as a user would, then waits for one outcome:
// "refused" when Prism must say no, "accepted" when it must close to install.
// The window of Prism must accept --remote-debugging-port=9222.
import { connect, until } from "./window.mjs";

const [expected] = process.argv.slice(2);
const { run, closed } = await connect();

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
  await until("Prism to close", 60, async () => closed());
  console.log("Prism closed to install the update");
}
process.exit(0);
