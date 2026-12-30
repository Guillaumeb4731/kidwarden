// Langue de l'interface : celle de la session, donnée par le côté Rust (commande
// Tauri « lang »), fixée une fois avant l'affichage. Les messages du démon (Text)
// arrivent dans toutes les langues : tx() prend la bonne.

import { fr, type Messages } from "./i18n/fr.ts";
import { en } from "./i18n/en.ts";
import { es } from "./i18n/es.ts";
import { it } from "./i18n/it.ts";

export type Lang = "fr" | "en" | "es" | "it";
/// Message du démon, dans les quatre langues (core/src/i18n.rs).
export type Text = Record<Lang, string>;

const ALL: Record<Lang, Messages> = { fr, en, es, it };

export let lang: Lang = "en";
/// Textes de l'interface dans la langue choisie.
export let m: Messages = en;

export function setLang(l: string) {
  lang = Object.hasOwn(ALL, l) ? (l as Lang) : "en";
  m = ALL[lang];
  document.documentElement.lang = lang;
}

const isText = (v: unknown): v is Text =>
  typeof v === "object" && v !== null && typeof (v as Text).en === "string";

/// Texte d'un message du démon ; accepte aussi une erreur quelconque.
export function tx(t: Text | string | null | undefined | unknown): string {
  if (t == null) return "";
  return isText(t) ? t[lang] : `${t}`;
}
