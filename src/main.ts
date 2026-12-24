import "@fontsource-variable/mona-sans/standard.css";
import { mount } from "svelte";
import App from "./App.svelte";
import "./app.css";
import { language } from "./lib/i18n";

document.documentElement.lang = language;

export default mount(App, { target: document.getElementById("app")! });
