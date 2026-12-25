// Chooses a picture for the screen of the demo graphics card, as a user would.
// An optional argument gives the port of the window.
import { execFileSync } from "node:child_process";
import { resolve } from "node:path";
import { connect, until } from "./window.mjs";

const { run } = await connect(process.argv[2]);
const click = (what, element) => until(what, 30, () => run(`(() => { const e = ${element}; e?.click(); return !!e; })()`));

await click("the graphics card", `[...document.querySelectorAll(".targets button")].find((b) => /graphi/i.test(b.textContent))`);
await click("its screen", `document.querySelectorAll("aside header input")[1]`);
await click("the picture", `document.querySelectorAll(".contents input")[1]`);
await click("the button", `[...document.querySelectorAll("aside .button")].find((b) => /Choisir|Choose|Changer|Change/.test(b.textContent))`);
const answer = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "scripts/answer-file-window.ps1", resolve("src-tauri/icons/128x128.png")];
console.log(execFileSync("powershell", answer).toString().trim());
// Only there once the picture is read.
await until("the button that sends it", 20, () => run(`[...document.querySelectorAll("aside .button")].some((b) => /Envoyer|Send/.test(b.textContent) && !b.disabled)`));
await click("cancel", `[...document.querySelectorAll("aside .button")].find((b) => /Annuler|Cancel/.test(b.textContent))`);
console.log("the picture can be sent");
process.exit(0);
