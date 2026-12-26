// The Home Assistant dashboard card, built into a single file.
import { mount, unmount } from "svelte";
import controls from "../lib/controls.css?inline";
import { setLanguage } from "../lib/i18n";
import Card from "./Card.svelte";
import { Home, type Config, type Hass } from "./home.svelte";

const NAME = "prism-card";

class PrismCard extends HTMLElement {
  #home = new Home();
  #ready = false;
  #view: Record<string, unknown> | null = null;

  constructor() {
    super();
    const style = document.createElement("style");
    style.textContent = `p, h3 { margin: 0; } ${controls}`;
    this.attachShadow({ mode: "open" }).append(style);
  }

  setConfig(config: Config) {
    this.#home.config = config;
  }

  set hass(hass: Hass) {
    if (!this.#ready) setLanguage(hass.language);
    this.#ready = true;
    this.#home.update(hass);
    this.#show();
  }

  connectedCallback() {
    this.#show();
  }

  disconnectedCallback() {
    if (this.#view) void unmount(this.#view);
    this.#view = null;
  }

  #show() {
    if (this.#view || !this.#ready || !this.isConnected) return;
    this.#view = mount(Card, { target: this.shadowRoot!, props: { home: this.#home } });
  }

  getCardSize() {
    return 10;
  }

  getGridOptions() {
    return { columns: "full", min_columns: 6 };
  }

  static getStubConfig() {
    return {};
  }

  static getConfigForm() {
    return {
      schema: [
        { name: "title", selector: { text: {} } },
        { name: "device_id", selector: { device: { integration: "mqtt" } } },
      ],
    };
  }
}

if (!customElements.get(NAME)) {
  customElements.define(NAME, PrismCard);
  const cards = ((window as { customCards?: unknown[] }).customCards ??= []);
  cards.push({ type: NAME, name: "Prism", description: "The RGB lights of a gaming PC", preview: false });
}
