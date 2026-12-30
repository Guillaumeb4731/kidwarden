import { mount } from "svelte";
import "./style.css";
import App from "./App.svelte";
import { setLang } from "./lib/i18n.ts";

// la langue d'abord : tous les textes en dépendent
window.__TAURI__.core
  .invoke("lang")
  .catch(() => "en")
  .then((lang) => {
    setLang(`${lang}`);
    mount(App, { target: document.body });
  });
